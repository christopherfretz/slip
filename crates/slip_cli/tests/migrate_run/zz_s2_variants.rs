//! Review probes: S2 linkage-identity guard variants. Each case runs
//! `slip migrate run`, links the post-image against a provider compiled from
//! the PRE-image headers (the provider is not in the compilation database),
//! runs the binary, and runs `slip verify`. A wrong answer is a run whose
//! verify accepts the image while the post-image fails to link (or run)
//! against the unseen provider.
use super::*;

struct Outcome {
    root: case_scratch::Scratch,
    summary: Value,
    pins: String,
    patch: String,
    stop: String,
}

fn run_case(tag: &str, files: &[(&str, &str)], cdb_units: &[&str]) -> Outcome {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (rel, body) in files {
        let path = src.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, body).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), cdb_units);
    let policy = root.join("policy");
    fs::write(&policy, "").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
        ("--patch", &root.join("final.patch")),
        ("--relative-to", &src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let stop = get_str(&summary, "stop_reason").unwrap_or("?").to_owned();
    let rounds = match get_field(&summary, "rounds") {
        Some(Value::Array(r)) => r.len(),
        _ => 0,
    };
    let pins = (1..=rounds)
        .filter_map(|n| fs::read_to_string(root.join(format!("store/pins-explain.{n}"))).ok())
        .collect::<Vec<_>>()
        .join("\n");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Outcome { root, summary, pins, patch, stop }
}

/// Ok(()) when the post-image links against the pre-image provider and exits 0.
fn link_with_provider(tag: &str, root: &Path, client: &str, provider: &str) -> Result<(), String> {
    let src = root.join("src");
    let vfs = root.join("vfs.json");
    let p_src = root.join("provider.cpp");
    let p_obj = root.join("provider.o");
    fs::write(&p_src, provider).unwrap();
    let out = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-c"])
        .arg(format!("-I{}", src.display()))
        .arg(&p_src)
        .arg("-o")
        .arg(&p_obj)
        .output()
        .unwrap();
    assert!(out.status.success(), "{tag}: provider: {}", String::from_utf8_lossy(&out.stderr));
    let obj = root.join("client.o");
    let out = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-c"])
        .arg(format!("-I{}", src.display()))
        .arg("-ivfsoverlay")
        .arg(&vfs)
        .arg(src.join(client))
        .arg("-o")
        .arg(&obj)
        .output()
        .unwrap();
    if !out.status.success() {
        return Err(format!("compile post: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let bin = root.join("prog");
    let out = oracle::oracle()
        .link()
        .arg("-std=c++20")
        .arg(&p_obj)
        .arg(&obj)
        .arg("-o")
        .arg(&bin)
        .output()
        .unwrap();
    if !out.status.success() {
        return Err(format!("link post: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let status = proc::program(&bin).status().unwrap();
    if status.code() != Some(0) {
        return Err(format!("run post: {status}"));
    }
    Ok(())
}

fn verify_report(tag: &str, outcome: &Outcome) -> Value {
    let root: &Path = &outcome.root;
    let src = root.join("src");
    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", verify_store.clone()),
        ("--owned", src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let ov_id = Digest::from_hex(get_str(&outcome.summary, "overlay").unwrap()).unwrap();
    wp343_publish_overlay(&root.join("store"), &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&outcome.summary, "units") else {
        panic!("{tag}: units");
    };
    let ids: Vec<_> = units.iter().map(|u| get_str(u, "observer").unwrap()).collect();
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let report_path = root.join("verify-report.json");
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store),
        ("--declared", root.join("declared.decl")),
        ("--harness-selection", selection),
        ("--report", report_path.clone()),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    json::parse(&fs::read(&report_path).unwrap()).unwrap()
}

/// The fail-closed property: when verify accepts, the post-image must link
/// against the unseen provider and run.
fn check_fail_closed(tag: &str, files: &[(&str, &str)], provider: &str) {
    let out = run_case(tag, files, &["m.cpp"]);
    if get_field(&out.summary, "overlay") == Some(&Value::Null) {
        // Nothing was edited: the pre-image links by construction.
        eprintln!("PROBE {tag}: stop={} no overlay (no edit)\n--- pins ---\n{}", out.stop, out.pins);
        return;
    }
    let linked = link_with_provider(tag, &out.root, "m.cpp", provider);
    let report = verify_report(tag, &out);
    let verdict = get_str(&report, "verdict").unwrap_or("?").to_owned();
    eprintln!(
        "PROBE {tag}: stop={} verify={verdict} linked={:?}\n--- patch ---\n{}\n--- pins ---\n{}",
        out.stop, linked, out.patch, out.pins
    );
    assert!(
        verdict != "verified" || linked.is_ok(),
        "{tag}: WRONG: verify accepted an image that does not link against the unseen provider: {:?}\n{}",
        linked,
        out.patch
    );
}

/// Variant 1: a declared-only function OUTSIDE `--from` (no stay reason of its
/// own) takes a moving type; the provider is unseen.
#[test]
fn zz_s2_outside_namespace_declared_only_takes_mover() {
    let h = "\
namespace legacy {
struct Key { int v; };
inline int moves() { return 3; }
}
namespace other {
int take(legacy::Key k);
}
";
    let m = "\
#include \"h.h\"
int main() { return other::take(legacy::Key{3}) - legacy::moves(); }
";
    let provider = "\
#include \"h.h\"
namespace other {
int take(legacy::Key k) { return k.v; }
}
";
    check_fail_closed("zz-s2-outside-ns", &[("h.h", h), ("m.cpp", m)], provider);
}

/// Variant 2: a declared-only function template used by implicit instantiation;
/// the unseen provider holds the explicit instantiation definition.
#[test]
fn zz_s2_template_explicit_instantiation_in_provider() {
    let h = "\
namespace legacy {
struct Key { int v; };
template <class T> int score(T t);
inline int moves() { return 3; }
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::score(legacy::Key{3}) - legacy::moves(); }
";
    let provider = "\
#include \"h.h\"
namespace legacy {
template <class T> int score(T t) { return t.v; }
template int score<Key>(Key);
}
";
    check_fail_closed("zz-s2-explicit-inst", &[("h.h", h), ("m.cpp", m)], provider);
}

/// Variant 3: a declared-only function whose parameter is a template-id of a
/// staying template with a moving argument via a function pointer NTTP.
#[test]
fn zz_s2_nttp_function_pointer_mover() {
    let h = "\
namespace legacy {
inline int moves() { return 3; }
template <int (*F)()> struct Tag { int v; };
int take(Tag<&moves> t);
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::take(legacy::Tag<&legacy::moves>{3}) - legacy::moves(); }
";
    let provider = "\
#include \"h.h\"
namespace legacy {
int take(Tag<&moves> t) { return t.v; }
}
";
    check_fail_closed("zz-s2-nttp", &[("h.h", h), ("m.cpp", m)], provider);
}

/// Variant 4: a declared-only function template whose return type names a
/// moving trait template in a dependent context (SFINAE, as in BitmaskEnum).
#[test]
fn zz_s2_sfinae_return_type_names_moving_trait() {
    let h = "\
namespace legacy {
template <class T> struct is_ok { static constexpr bool value = true; };
template <bool B, class T> struct enable { using type = T; };
template <class T> typename enable<is_ok<T>::value, int>::type pick(T t);
inline int moves() { return 3; }
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::pick(3) - legacy::moves(); }
";
    let provider = "\
#include \"h.h\"
namespace legacy {
template <class T> typename enable<is_ok<T>::value, int>::type pick(T t) { return t; }
template int pick<int>(int);
}
";
    check_fail_closed("zz-s2-sfinae", &[("h.h", h), ("m.cpp", m)], provider);
}

/// Variant 5: a staying class whose virtual key function is declared only
/// (its vtable and typeinfo live in the unseen provider) derives from a
/// moving base with an inline key-less body.
#[test]
fn zz_s2_vtable_provider_with_moving_base() {
    let h = "\
namespace legacy {
struct Base { virtual int f() const { return 1; } virtual ~Base() = default; };
struct Shape : Base { int f() const override; };
inline int moves() { return 3; }
}
";
    let m = "\
#include \"h.h\"
int main() {
  legacy::Shape s;
  legacy::Base &b = s;
  return b.f() - legacy::moves() + (dynamic_cast<legacy::Shape *>(&b) ? 0 : 1);
}
";
    let provider = "\
#include \"h.h\"
namespace legacy {
int Shape::f() const { return 3; }
}
";
    check_fail_closed("zz-s2-vtable", &[("h.h", h), ("m.cpp", m)], provider);
}

/// M-4 attack: the macro body's using-declaration introduces an operator
/// overload set split by the plan (one overload is declared-only and stays
/// through S2, the other moves). Rewriting the body to the moving namespace
/// would drop the staying overload from every expansion.
#[test]
fn zz_m4_using_overload_set_split_by_s2_stayer() {
    let h = "\
namespace legacy::detail {
enum class E { One = 1 };
enum class F { One = 1 };
constexpr E operator~(E v) { return v; }
F operator~(F v);
}
#define ENABLE() using ::legacy::detail::operator~;
namespace legacy::first {
ENABLE()
inline int a() {
  return static_cast<int>(operator~(detail::E::One)) + static_cast<int>(operator~(detail::F::One));
}
}
";
    let m = "\
#include \"h.h\"
int main() { return legacy::first::a() - 2; }
";
    let provider = "\
#include \"h.h\"
namespace legacy::detail {
F operator~(F v) { return v; }
}
";
    check_fail_closed("zz-m4-split-set", &[("h.h", h), ("m.cpp", m)], provider);
}

/// Variant 6: a staying class whose key function lives in the unseen provider
/// derives from a moving base whose key function is defined in the closed
/// world: the provider's `typeinfo for Shape` names `typeinfo for legacy::Base`,
/// which the post-image emits only under the new name.
#[test]
fn zz_s2_typeinfo_of_moving_base_defined_in_closed_world() {
    let h = "\
namespace legacy {
struct Base { virtual int f() const; virtual ~Base() = default; };
struct Shape : Base { int f() const override; };
inline int moves() { return 3; }
}
";
    let m = "\
#include \"h.h\"
namespace legacy {
int Base::f() const { return 1; }
}
int main() {
  legacy::Shape s;
  legacy::Base &b = s;
  return b.f() - legacy::moves() + (dynamic_cast<legacy::Shape *>(&b) ? 0 : 1);
}
";
    let provider = "\
#include \"h.h\"
namespace legacy {
int Shape::f() const { return 3; }
}
";
    check_fail_closed("zz-s2-typeinfo", &[("h.h", h), ("m.cpp", m)], provider);
}
