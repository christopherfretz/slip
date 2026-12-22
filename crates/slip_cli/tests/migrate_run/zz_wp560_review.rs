//! Review probes for WP-560 (judged empty opening before a directive pair).
//! Each probe prints its outcome; the image is compiled with clang whenever
//! a patch is published.
use super::wp463_ladders::report;
use super::*;

const BITS: &str = "#pragma once\nnamespace legacy { struct Bits { unsigned width; }; }\n";
const OLD: &str = "#pragma once\nnamespace legacy { int spare(); }\n";
const USE: &str = "template<class F> void each(unsigned n, F f) { f(Bits{n}); }\n";

fn go(label: &str, files: &[(&str, String)], order: &[&str], from: &str, to: &str) -> (Value, String) {
    let root = test_root(label);
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let db = write_cdb(&src, oracle::oracle().as_command_word(), order);
    let mut args = os(&[
        "migrate", "run", "--from", from, "--to", to, "-j", "1", "--judged-control", "--judge-rounds", "20",
    ]);
    let summary = root.join("summary.json");
    let vfs = root.join("vfs.json");
    let patch = root.join("final.patch");
    let policy = root.join("policy");
    fs::write(&policy, "").unwrap();
    for (flag, file) in [
        ("--db", &db),
        ("--policy", &policy),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--store", &root.join("store")),
        ("--relative-to", &src),
        ("--summary", &summary),
        ("--vfs", &vfs),
        ("--patch", &patch),
    ] {
        args.extend([flag.into(), file.as_os_str().into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let result = json::parse(&fs::read(summary).unwrap()).unwrap();
    let patch = fs::read_to_string(patch).unwrap_or_default();
    if let Ok(dir) = std::env::var("ZZ560_OUT") {
        fs::copy(root.join("summary.json"), Path::new(&dir).join(format!("{label}.json"))).unwrap();
        fs::write(Path::new(&dir).join(format!("{label}.patch")), &patch).unwrap();
    }
    if !patch.is_empty() {
        wp343_compile_image("zz560", &src, &vfs, order, &patch);
    }
    let control = report(&result).get("judged_control").cloned();
    let skips = control
        .as_ref()
        .and_then(|c| get_field(c, "directive_skips").and_then(Value::as_array).map(<[Value]>::to_vec))
        .unwrap_or_default();
    eprintln!(
        "PROBE {label}: stop={:?} anchors={:?} verified={:?} skips={:?}\nPATCH<<\n{patch}>>",
        get_str(&result, "stop_reason"),
        get_u64(&result, "namespace_anchor_count"),
        result.get("verify_accepted"),
        skips
    );
    (result, patch)
}

fn files(header: String, nested: bool) -> Vec<(&'static str, String)> {
    let ns = if nested { "outer::legacy" } else { "legacy" };
    vec![
        ("bits.h", BITS.replace("legacy", ns)),
        ("shared.h", header),
        ("dep/old.h", OLD.replace("legacy", ns)),
        ("m.cpp", "#include \"shared.h\"\n#include \"dep/old.h\"\n".into()),
    ]
}

// P1: a directive at global scope, late opening (anchor token = `using`).
#[test]
fn zz560_file_scope_directive_late_opening() {
    for (label, written) in [("zz560-global", "legacy"), ("zz560-global-rooted", "::legacy")] {
        let header = format!("#pragma once\n#include \"bits.h\"\nusing namespace {written};\n{USE}");
        let (r, patch) = go(label, &files(header, false), &["m.cpp"], "legacy", "acme");
        assert_eq!(get_str(&r, "stop_reason"), Some("refusal_free"), "{patch}");
    }
}

// P2: written `legacy` inside `namespace outer`, nominating outer::legacy.
// A file-scope `namespace legacy {}` would declare ::legacy, a different
// namespace. Either the right scope or no candidate; never a wrong image.
#[test]
fn zz560_relative_name_inside_its_parent() {
    let header =
        format!("#pragma once\n#include \"bits.h\"\nnamespace outer {{\nusing namespace legacy;\n{USE}}}\n");
    let (r, patch) =
        go("zz560-relative", &files(header, true), &["m.cpp"], "outer::legacy", "outer::acme");
    assert!(!patch.contains("+namespace legacy {}"), "{patch}");
    // The brief: the declaration goes to the scope that makes the written
    // name resolve. At head the site ends no_common_directive_form.
    assert_eq!(get_str(&r, "stop_reason"), Some("refusal_free"), "{patch}");
    assert!(patch.contains("+namespace outer { namespace legacy {} } namespace outer {"), "{patch}");
}

// P3: two readers whose outer lexical opening differs (one includes the
// header inside a namespace). The readers do not agree on a file token.
#[test]
fn zz560_readers_disagree_on_the_outer_opening() {
    let header = format!("#pragma once\n#include \"bits.h\"\nnamespace {{\nusing namespace legacy;\n{USE}}}\n");
    let mut f = files(header, false);
    f.push(("w.cpp", "#include \"bits.h\"\nnamespace wrap {\n#include \"shared.h\"\n}\n#include \"dep/old.h\"\n".into()));
    let (_r, patch) = go("zz560-disagree", &f, &["m.cpp", "w.cpp"], "legacy", "acme");
    assert!(!patch.contains("namespace legacy {}"), "{patch}");
}

// P4: enclosing linkage specification and inline namespace.
#[test]
fn zz560_linkage_and_inline_openings() {
    for (label, open, close) in [
        ("zz560-linkage", "extern \"C++\" {\nnamespace {\n", "}\n}\n"),
        ("zz560-inline", "inline namespace v1 {\n", "}\n"),
    ] {
        let header = format!("#pragma once\n#include \"bits.h\"\n{open}using namespace legacy;\n{USE}{close}");
        let _ = go(label, &files(header, false), &["m.cpp"], "legacy", "acme");
    }
}

// P5: qualified rule, old root never opened later: WP-558's new-only form is
// now offered for qualified rules when anchors are on (new_only.rs:68).
#[test]
fn zz560_qualified_new_only_wins_when_never_opened() {
    let header = format!("#pragma once\n#include \"bits.h\"\nnamespace {{\nusing namespace outer::legacy;\n{USE}}}\n");
    let mut f = files(header, true);
    f[3] = ("m.cpp", "#include \"shared.h\"\n".into());
    let (r, patch) = go("zz560-qual-none", &f, &["m.cpp"], "outer::legacy", "outer::acme");
    assert_eq!(get_str(&r, "stop_reason"), Some("refusal_free"), "{patch}");
    assert_eq!(get_u64(&r, "namespace_anchor_count"), Some(0));
}

// P6: two directives under ONE outer opening share one file-scope slot.
#[test]
fn zz560_two_directives_share_one_outer_opening() {
    let header = "#pragma once\n#include \"bits.h\"\nnamespace detail {\nusing namespace legacy;\ninline Bits a{1};\nnamespace inner {\nusing namespace legacy;\ninline Bits b{2};\n}\n}\n".to_owned();
    let (r, patch) = go("zz560-shared-slot", &files(header, false), &["m.cpp"], "legacy", "acme");
    assert_eq!(get_str(&r, "stop_reason"), Some("refusal_free"), "{patch}");
}

// P7: readers disagree on the outer opening, but both places are global
// scope (one reader includes the header inside extern "C++").
#[test]
fn zz560_readers_disagree_linkage_includer() {
    let header = format!("#pragma once\n#include \"bits.h\"\nnamespace {{\nusing namespace legacy;\n{USE}}}\n");
    let mut f = files(header, false);
    f.push(("w.cpp", "#include \"bits.h\"\nextern \"C++\" {\n#include \"shared.h\"\n}\n#include \"dep/old.h\"\n".into()));
    // At head: base_verified, no_common_directive_form. With the readers'
    // file-anchor agreement check (anchors.rs:224) removed, this publishes
    // and both readers compile: no shipped test pins that guard.
    let _ = go("zz560-disagree-linkage", &f, &["m.cpp", "w.cpp"], "legacy", "acme");
}
