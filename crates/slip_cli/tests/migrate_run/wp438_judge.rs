use super::*;

const SOURCE: &str = r#"
#include "dep/lookup.h"
namespace legacy::detail {
struct Number { int n; };
Number &operator+=(Number &, long);
int hash_value(Number);
}
Number &detail::operator+=(Number &a, long b) { a.n += int(b); return a; }
int detail::hash_value(Number a) { return a.n; }
int main() { Number a{1}; return detail::hash_value(a += 3L) - 4; }
"#;

fn run(root: &Path, limit: &str, source: &str, policy: &str, unrelated_refusal: bool) -> Value {
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(src.join("m.cpp"), source).unwrap();
    fs::write(
        dep.join("lookup.h"),
        "namespace legacy::detail {\n#if 1\ninline int fixed() { return 0; }\n#endif\n}\n\
         using namespace legacy;\nusing namespace detail;\n",
    )
    .unwrap();
    let mut units = vec!["m.cpp"];
    if unrelated_refusal {
        fs::write(src.join("own.h"), wp378_namespace_pin::WP378_REGISTRY).unwrap();
        fs::write(src.join("r.cpp"), wp378_namespace_pin::WP378_REGISTRY_USER).unwrap();
        units.push("r.cpp");
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &units);
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--judge-rounds",
        limit,
    ]);
    let summary = root.join("summary.json");
    let policy_file = root.join("policy");
    fs::write(&policy_file, policy).unwrap();
    for (flag, path) in [
        ("--policy", policy_file),
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", dep),
        ("--store", root.join("store")),
        ("--summary", summary.clone()),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    json::parse(&fs::read(summary).unwrap()).unwrap()
}

fn count(summary: &Value, name: &str) -> u64 {
    get_field(summary, "rounds")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|round| get_u64(round, name))
        .sum()
}

#[test]
fn wp438_post_parse_certifies_the_conditional_namespace_view() {
    let disabled = test_root("wp438-judge-disabled");
    let summary = run(&disabled, "0", SOURCE, "", false);
    assert_eq!(count(&summary, "m4.rq.judge.passes"), 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.cert.post"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("refused"), "{summary:?}");

    let enabled = test_root("wp438-judge-enabled");
    let summary = run(&enabled, "4", SOURCE, "", false);
    let passes = count(&summary, "m4.rq.judge.passes");
    assert!((1..=4).contains(&passes), "{summary:?}");
    assert!(count(&summary, "m4.rq.cert.post") > 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.unobserved"), 0, "{summary:?}");
    let records: Vec<_> = get_field(&summary, "rounds")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|round| get_field(round, "judge_passes").and_then(Value::as_array))
        .flatten()
        .collect();
    assert_eq!(records.len() as u64, passes);
    let final_pass = records.last().unwrap();
    assert_eq!(get_str(final_pass, "overlay"), get_str(&summary, "overlay"));
    assert_eq!(get_u64(final_pass, "m4.rq.cert.post"), Some(count(&summary, "m4.rq.cert.post")));
    assert_eq!(get_u64(final_pass, "judge_unattributed"), Some(0));
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let patch = fs::read_to_string(enabled.join("final.patch")).unwrap();
    assert!(patch.contains("acme::detail::hash_value"), "{patch}");
    assert!(
        !patch.lines().any(|line| {
            (line.starts_with("--- ") || line.starts_with("+++ ")) && line.contains("dep/lookup.h")
        }),
        "{patch}"
    );
    wp343_compile_image(
        "wp438",
        &enabled.join("src"),
        &enabled.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp438_post_parse_certifies_a_dependent_overload_set() {
    let source = "namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
int main() { return call(42) - 42; }
";
    let disabled = test_root("wp438-kj1-disabled");
    let baseline = run(&disabled, "0", source, "", false);
    assert_eq!(count(&baseline, "m4.rq.cert.post"), 0, "{baseline:?}");

    let enabled = test_root("wp438-kj1-enabled");
    let summary = run(&enabled, "4", source, "", false);
    assert_eq!(count(&summary, "m4.rq.cert.post"), 1, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.refuted"), 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.judge.unobserved"), 0, "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let store = Store::open(&enabled.join("store"), Access::Shared).unwrap();
    let overlay =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap()).unwrap();
    let [binding] = overlay.spelling_roles.as_slice() else {
        panic!("expected one definition-time obligation, got {:?}", overlay.spelling_roles);
    };
    assert_eq!(binding.role, slip_model::overlay::SpellingRole::DEFINITION_CANDIDATES);
    assert!(binding.candidate_only);
    assert_eq!(&source[binding.pre_lo as usize..binding.pre_hi as usize], "legacy::pick");
    let patch = fs::read_to_string(enabled.join("final.patch")).unwrap();
    assert!(patch.contains("return acme::pick(t);"), "{patch}");
    wp343_compile_image(
        "wp438-kj1",
        &enabled.join("src"),
        &enabled.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp438_split_namespace_has_no_whole_prefix_certificate() {
    let source = "namespace legacy { struct Stay {}; }
namespace legacy {
template<class T> int pick(Stay, T t) { return int(t); }
int pick(Stay, int t) { return t; }
}
template<class T> int call(legacy::Stay s, T t) { return legacy::pick(s, t); }
int main() { return call(legacy::Stay{}, 42) - 42; }
";
    let root = test_root("wp438-kj1-split");
    let summary = run(
        &root,
        "4",
        source,
        "stay legacy::Stay
",
        false,
    );
    assert_eq!(count(&summary, "m4.rq.judge.passes"), 0, "{summary:?}");
    assert_eq!(count(&summary, "m4.rq.cert.post"), 0, "{summary:?}");
}

#[test]
fn wp438_judges_spellings_before_adopting_unrelated_pins() {
    let disabled = test_root("wp438-early-judge-disabled");
    let ordinary = run(&disabled, "0", SOURCE, "", true);
    let enabled = test_root("wp438-early-judge-enabled");
    let previewed = run(&enabled, "4", SOURCE, "", true);
    let first = get_field(&previewed, "rounds").unwrap().as_array().unwrap().first().unwrap();
    let passes = get_field(first, "judge_passes").unwrap().as_array().unwrap();
    assert_eq!(passes.len(), 1, "{previewed:?}");
    assert_eq!(get_field(&passes[0], "preview"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(first, "m4.rq.cert.post"), Some(3), "{previewed:?}");
    assert_eq!(get_str(first, "edit_set_state"), Some("refused"), "{previewed:?}");
    assert!(get_u64(first, "pins_added").is_some_and(|n| n > 0), "{previewed:?}");
    assert_ne!(get_str(&passes[0], "overlay"), get_str(&previewed, "overlay"));
    let id = Digest::from_hex(get_str(&passes[0], "overlay").unwrap()).unwrap();
    let store = Store::open(&enabled.join("store"), Access::Shared).unwrap();
    let overlay =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap()).unwrap();
    assert!(store.read_object(Object::EditSet, &overlay.edits).unwrap().is_none());

    let pins = |root: &Path| fs::read_to_string(root.join("store/pins-explain.1")).unwrap();
    let ordinary_pins = pins(&disabled);
    let previewed_pins = pins(&enabled);
    let m_refusal =
        |line: &str| line.contains("admit_image_lookup_failed") && line.contains("/m.cpp\t");
    assert!(ordinary_pins.lines().any(m_refusal), "{ordinary:?}");
    assert!(!previewed_pins.lines().any(m_refusal), "{previewed_pins}");
    assert!(previewed_pins.contains("macro_body"), "{previewed_pins}");
}
