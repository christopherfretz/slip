//! Review probes for WP-558 (not permanent tests).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const BITS: &str = "namespace legacy { struct Bits { unsigned width; }; }\n";
const HEADER: &str = "#include \"bits.h\"\nnamespace {\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n}\n";
const OLD: &str = "namespace legacy { int spare(); }\n";

fn go(label: &str, header: &str, source: &str, old: &str) -> (Value, String) {
    let root = test_root(label);
    let files = vec![("bits.h", BITS), ("shared.h", header), ("dep/old.h", old)];
    let summary = run_with_options(&root, "20", source, "", &files, &["--judged-control"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    if let Some(keep) = std::env::var_os("ZZ_KEEP") {
        let dir = std::path::Path::new(&keep).join(label);
        fs::create_dir_all(&dir).unwrap();
        fs::copy(root.join("summary.json"), dir.join("summary.json")).unwrap();
        fs::write(dir.join("final.patch"), &patch).unwrap();
    }
    let control = report(&summary).get("judged_control").unwrap();
    eprintln!(
        "{label}: stop_reason={:?} control_stop={:?} skips={:?}\nPATCH\n{patch}",
        get_str(&summary, "stop_reason"),
        get_str(control, "stop"),
        control.get("directive_skips")
    );
    (summary, patch)
}

fn directives(patch: &str) -> Vec<&str> {
    patch.lines().filter(|l| l.starts_with("+using namespace")).collect()
}

// The measured KnownBitsTest shape: the header has ONE directive in an
// unnamed namespace and no later directive; the reader includes a read-only
// header that opens the old root after the header, then writes its own
// file-scope `using namespace legacy;`, then uses the header's template.
// Brief TESTS #1: the reader clears and the image publishes.
#[test]
fn zz_wp558_measured_shape_with_the_readers_own_later_directive() {
    let source = "#include \"shared.h\"\n#include \"dep/old.h\"\nusing namespace legacy;\n\
                  namespace {\nunsigned w() { unsigned n = 0; each(1u, [&](Bits b) { n = b.width; }); return n; }\n}\n\
                  unsigned call() { return w(); }\n";
    let (summary, patch) = go("zz558-measured", HEADER, source, OLD);
    assert!(patch.contains("+namespace acme { struct Bits"), "moved: {patch}");
    assert_eq!(directives(&patch), ["+using namespace ::acme;"], "{summary:?}");
}

// WA attack: between the late opening and the second directive, an
// unqualified call selects legacy::spare(int) through the FIRST directive over
// a global competitor. The new-only form would silently select ::spare(long).
#[test]
fn zz_wp558_overload_through_the_first_directive_before_the_second() {
    let header = "#include \"bits.h\"\nnamespace {\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n}\n\
                  long spare(long);\n#include \"dep/old.h\"\ninline long pick() { return spare(1); }\n\
                  namespace { using namespace legacy; }\n";
    let old = "namespace legacy { int spare(int); }\n";
    let (_summary, patch) = go("zz558-overload", header, "#include \"shared.h\"\nlong q() { return pick(); }\n", old);
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}

// Same, through a template's definition-context unqualified lookup.
#[test]
fn zz_wp558_template_definition_lookup_through_the_first_directive() {
    let header = "#include \"bits.h\"\nnamespace {\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n}\n\
                  long spare(long);\n#include \"dep/old.h\"\ntemplate<class T> long tpick(T t) { return spare(t); }\n\
                  namespace { using namespace legacy; }\n";
    let old = "namespace legacy { int spare(int); }\n";
    let (_summary, patch) = go("zz558-template", header, "#include \"shared.h\"\nlong q() { return tpick(1); }\n", old);
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
}

// Control for the two attacks: same header without the competitor or the
// use; the new-only form is expected to publish (positive path reached).
#[test]
fn zz_wp558_attack_control_positive_path() {
    let header = "#include \"bits.h\"\nnamespace {\nusing namespace legacy;\ntemplate<class F> void each(unsigned n, F f) { f(Bits{n}); }\n}\n\
                  long spare(long);\n#include \"dep/old.h\"\ninline long pick() { return spare(1L); }\n\
                  namespace { using namespace legacy; }\n";
    let old = "namespace legacy { int spare(int); }\n";
    let (_summary, patch) = go("zz558-control", header, "#include \"shared.h\"\nlong q() { return pick(); }\n", old);
    assert_eq!(directives(&patch), ["+using namespace ::acme;"], "{patch}");
}

// Keyless reaches through the directive (the `unkeyed` arm of the guard).
// Two readers as in wp558's conflict(): one sees the read-only opening
// before the header and uses a name from it.
fn keyless(label: &str, old: &str, use_old: &str) {
    let root = test_root(label);
    let other = format!("#include \"dep/old.h\"\n#include \"shared.h\"\n{use_old}\n");
    let files = vec![("bits.h", BITS), ("shared.h", HEADER), ("dep/old.h", old), ("b.cpp", other.as_str())];
    let main = "#include \"shared.h\"\n#include \"dep/old.h\"\n";
    let summary = run_with_options(&root, "20", main, "", &files, &["--judged-control"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let control = report(&summary).get("judged_control").unwrap();
    eprintln!("{label}: stop_reason={:?} skips={:?} units={}\nPATCH\n{patch}", get_str(&summary, "stop_reason"), control.get("directive_skips"), rows(control, "units").len());
    assert_ne!(directives(&patch), ["+using namespace ::acme;"], "WA: new-only accepted: {patch}");
    let [skip] = rows(control, "directive_skips") else { panic!("{control:?}") };
    assert_eq!(get_str(skip, "reason"), Some("old_directive_view_in_use"));
    assert_eq!(rows(control, "units").len(), 1, "no new-only trial");
}

#[test]
fn zz_wp558_keyless_enumerator() {
    keyless("zz558-enum", "namespace legacy { enum { kSpare = 3 }; }\n", "int f() { return kSpare; }");
}

#[test]
fn zz_wp558_keyless_macro_declared() {
    keyless("zz558-macro", "#define ZZ_DECL int spare();\nnamespace legacy { ZZ_DECL }\n", "int f() { return spare(); }");
}

#[test]
fn zz_wp558_keyless_typedef() {
    keyless("zz558-typedef", "namespace legacy { typedef int Spare; }\n", "Spare f();");
}

#[test]
fn zz_wp558_keyless_nested_namespace() {
    keyless("zz558-nested", "namespace legacy { namespace detail { int spare(); } }\n", "int f() { return detail::spare(); }");
}
