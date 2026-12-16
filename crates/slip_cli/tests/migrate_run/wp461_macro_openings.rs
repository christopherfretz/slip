//! WP-461. An expansion may specialize a primary in an opening that stays
//! inside the macro. Its definition alone contributes no such declaration.
use super::*;

const TRAITS: &str = "namespace legacy { namespace yaml {
template<class T> struct SequenceElementTraits { char value; };
} }
namespace legacy { namespace yaml {
template<class T> struct ScalarTraits { char bytes[2]; };
} }
namespace legacy { namespace yaml {
struct Reader {
  template<class T> static int size() { return sizeof(ScalarTraits<T>); }
};
} }
";
const SEQUENCE: &str = "#define REGISTER_SEQUENCE(T) namespace legacy { namespace yaml { \
    template<> struct SequenceElementTraits<T> { char bytes[4]; }; } }";
const SCALAR: &str = "#define REGISTER_SCALAR(T) namespace legacy { namespace yaml { \
    template<> struct ScalarTraits<T> { char bytes[8]; }; } }";
const INVOKE: &str = "REGISTER_SEQUENCE(int)";

fn run_readers(src: &Path, binary: &Path, vfs: Option<&Path>) {
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20");
    if let Some(overlay) = vfs {
        clang.arg("-ivfsoverlay").arg(overlay);
    }
    let output =
        clang.arg(src.join("a.cpp")).arg(src.join("b.cpp")).arg("-o").arg(binary).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(proc::program(binary).status().unwrap().success());
}

fn verify_readers(root: &Path, summary: &Value, patch: &str) {
    let store = root.join("store");
    let plan = get_str(summary, "plan").unwrap();
    let overlay = get_str(summary, "overlay").unwrap();
    let mut parse = os(&["parse", "-j", "1", "--plan", plan, "--store"]);
    parse.extend([store.clone().into(), "--owned".into(), root.join("src").into()]);
    let (code, out, err) = run_slip_env(&parse, None);
    assert_eq!(code, 0, "{out} {err}");
    let report = root.join("verify.json");
    let mut verify =
        os(&["verify", "-j", "1", "--plan", plan, "--round", "1", "--overlay", overlay]);
    for (flag, path) in
        [("--store", &store), ("--declared", &root.join("declared.decl")), ("--report", &report)]
    {
        verify.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&verify, None);
    assert_eq!(code, 0, "{out} {err}");
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    assert_eq!(get_field(&report, "closed_world_effective"), Some(&Value::Bool(true)));
    let observers = get_field(&report, "observers").unwrap();
    assert_eq!(get_u64(observers, "selected"), Some(2));
    assert_eq!(get_u64(observers, "strict_verified"), Some(2), "{report:?}");
    wp343_verified("macro-openings", &report, patch);
}

fn check_route(tag: &str, header_call: &str, second_call: &str, blocker: bool) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let expanded = !header_call.is_empty() || !second_call.is_empty();
    let expected = if expanded { 6 } else { 3 };
    let memory = if blocker { wp218_split_lookup::MIXED } else { "" };
    fs::write(
        src.join("traits.h"),
        format!("{memory}{TRAITS}{SEQUENCE}\n{SCALAR}\n{header_call}\n"),
    )
    .unwrap();
    // Use a different template argument here so the second reader may
    // specialize for int without an implicit instantiation in the first.
    fs::write(
        src.join("a.cpp"),
        format!(
            r#"#include "traits.h"
int second();
int main() {{
  return sizeof(legacy::yaml::SequenceElementTraits<char>) == 1 &&
         sizeof(legacy::yaml::ScalarTraits<char>) == 2 &&
         legacy::yaml::Reader::size<int>() == 2 && second() == {expected} ? 0 : 1;
}}
"#
        ),
    )
    .unwrap();
    fs::write(
        src.join("b.cpp"),
        format!(
            r#"#include "traits.h"
{second_call}
int second() {{
  return sizeof(legacy::yaml::SequenceElementTraits<int>) +
         sizeof(legacy::yaml::ScalarTraits<int>);
}}
"#
        ),
    )
    .unwrap();
    run_readers(&src, &root.join("pre"), None);
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp", "b.cpp"]);
    let patch = root.join("final.patch");
    let summary = root.join("summary.json");
    let vfs = root.join("vfs.json");
    let mut args =
        os(&["migrate", "run", "--from", "legacy", "--to", "acme", "--closed-world", "-j", "1"]);
    let policy = root.join("policy");
    let buffer = if blocker { "stay legacy::Buffer\n" } else { "" };
    fs::write(&policy, format!("{buffer}stay legacy::yaml::Reader\n")).unwrap();
    for (flag, path) in [
        ("--policy", &policy),
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--patch", &patch),
        ("--summary", &summary),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &vfs),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out} {err}");
    let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"));
    if blocker {
        let rounds = get_field(&summary, "rounds").unwrap().as_array().unwrap();
        let retries: Vec<_> =
            rounds.iter().map(|r| get_u64(r, "lookup_retries").unwrap()).collect();
        assert!(retries[0] > 0 && retries.len() > 1, "{retries:?}");
        assert!(retries[1..].iter().all(|&n| n == 0), "{retries:?}");
    }
    let stays = fs::read_to_string(root.join("store/stay-explain.1")).unwrap();
    assert_eq!(stays.contains("namespace_macro"), expanded, "{stays}");
    let patch = fs::read_to_string(patch).unwrap();
    assert_image_contains(&vfs, "traits.h", SEQUENCE);
    assert_image_contains(&vfs, "traits.h", SCALAR);
    if expanded {
        let site = if header_call.is_empty() { "b.cpp" } else { "traits.h" };
        assert_image_contains(&vfs, site, INVOKE);
    }
    assert_image_contains(&vfs, "traits.h", "sizeof(::acme::yaml::ScalarTraits<T>)");
    let sequence_ns = if expanded { "legacy" } else { "acme" };
    for (file, ty) in [("a.cpp", "char"), ("b.cpp", "int")] {
        assert_image_contains(
            &vfs,
            file,
            &format!("{sequence_ns}::yaml::SequenceElementTraits<{ty}>"),
        );
        assert_image_contains(&vfs, file, &format!("acme::yaml::ScalarTraits<{ty}>"));
    }
    run_readers(&src, &root.join("post"), Some(&vfs));
    verify_readers(&root, &summary, &patch);
}

#[test]
fn wp461_shared_specialization_pins_only_its_primary() {
    check_route("wp461-shared", INVOKE, "", false);
}

#[test]
fn wp461_only_second_reader_expands_but_both_keep_the_primary() {
    check_route("wp461-second", "", INVOKE, false);
}

#[test]
fn wp461_unexpanded_definitions_pin_neither_primary() {
    check_route("wp461-dormant", "", "", false);
}

/// WP-461 / WP-450. A separate opening has to take a pin before
/// Kiln can construct the split used by the retained reader.
#[test]
fn wp461_reasks_after_the_single_refused_opening_takes_its_pin() {
    check_route("wp461-retry", INVOKE, "", true);
}
