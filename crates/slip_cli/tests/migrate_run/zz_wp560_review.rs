//! Review probes for WP-560, second round: the switch and qualified rules.
//! Each probe prints its outcome; the image is compiled with clang whenever
//! a patch is published.
use super::wp463_ladders::report;
use super::*;

const BITS: &str = "#pragma once\nnamespace legacy { struct Bits { unsigned width; }; }\n";
const OLD: &str = "#pragma once\nnamespace legacy { int spare(); }\n";
const USE: &str = "template<class F> void each(unsigned n, F f) { f(Bits{n}); }\n";

fn go(
    label: &str,
    files: &[(&str, String)],
    order: &[&str],
    from: &str,
    to: &str,
    options: &[&str],
) -> (Value, String) {
    let root = test_root(label);
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let db = write_cdb(&src, oracle::oracle().as_command_word(), order);
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        from,
        "--to",
        to,
        "-j",
        "1",
        "--judged-control",
        "--judge-rounds",
        "20",
    ]);
    args.extend(os(options));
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
        .and_then(|c| {
            get_field(c, "directive_skips").and_then(Value::as_array).map(<[Value]>::to_vec)
        })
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

// With no later opening the ordinary single-target spelling publishes, also
// with the switch off. This shape does not exercise the qualified extension.
#[test]
fn zz560_r2_qualified_never_opened_publishes_without_the_extension() {
    let header = format!(
        "#pragma once\n#include \"bits.h\"\nnamespace {{\nusing namespace outer::legacy;\n{USE}}}\n"
    );
    let mut f = files(header, true);
    f[3] = ("m.cpp", "#include \"shared.h\"\n".into());
    let (r, patch) = go(
        "zz560-r2-qual-off",
        &f,
        &["m.cpp"],
        "outer::legacy",
        "outer::acme",
        &["--no-namespace-anchors"],
    );
    assert_eq!(get_str(&r, "stop_reason"), Some("refusal_free"), "{patch}");
    assert_eq!(get_u64(&r, "namespace_anchor_count"), Some(0));
}

// The same tree with the anchors on publishes the new root alone.
#[test]
fn zz560_r2_qualified_extension_is_on_by_default() {
    let header = format!(
        "#pragma once\n#include \"bits.h\"\nnamespace {{\nusing namespace outer::legacy;\n{USE}}}\n"
    );
    let mut f = files(header, true);
    f[3] = ("m.cpp", "#include \"shared.h\"\n".into());
    let (r, patch) = go("zz560-r2-qual-on", &f, &["m.cpp"], "outer::legacy", "outer::acme", &[]);
    assert_eq!(get_str(&r, "stop_reason"), Some("refusal_free"), "{patch}");
}

// Every reader includes the header inside `namespace wrap`. This shows
// whether the disagreement or the wrapping itself stops the proposal.
#[test]
fn zz560_r2_every_reader_wraps() {
    let header = format!("namespace {{\nusing namespace legacy;\n{USE}}}\n");
    let mut f = files(header, false);
    f[3] = (
        "m.cpp",
        "#include \"bits.h\"\nnamespace wrap {\n#include \"shared.h\"\n}\n#include \"dep/old.h\"\n"
            .into(),
    );
    let (_r, patch) = go("zz560-r2-wrap-all", &f, &["m.cpp"], "legacy", "acme", &[]);
    assert!(!patch.contains("namespace legacy {}"), "{patch}");
}

// The old root is opened by a later include in the header, ahead of a second
// directive in the same unnamed namespace (WP-558's shape), under a qualified
// rule. Only the extension of the new-root-only trial reaches this form.
fn later_directive(label: &str, options: &[&str]) -> (Value, String) {
    let header = format!(
        "#pragma once\n#include \"bits.h\"\nnamespace {{\nusing namespace outer::legacy;\n{USE}}}\n#include \"dep/old.h\"\nnamespace {{ using namespace outer::legacy; }}\n"
    );
    let mut f = files(header, true);
    f[3] = ("m.cpp", "#include \"shared.h\"\n".into());
    go(label, &f, &["m.cpp"], "outer::legacy", "outer::acme", options)
}

#[test]
fn zz560_r2_qualified_later_directive_with_anchors() {
    let (r, patch) = later_directive("zz560-r2-later-on", &[]);
    assert_eq!(get_str(&r, "stop_reason"), Some("refusal_free"), "{patch}");
    assert_eq!(get_u64(&r, "namespace_anchor_count"), Some(0), "{patch}");
}

#[test]
fn zz560_r2_qualified_later_directive_without_anchors() {
    let (r, patch) = later_directive("zz560-r2-later-off", &["--no-namespace-anchors"]);
    assert_eq!(get_str(&r, "stop_reason"), Some("base_verified"), "{patch}");
    assert!(patch.is_empty(), "{patch}");
}

// The enclosing namespace opening comes from a macro. The anchor needs a file
// spelling, so there is no third candidate.
#[test]
fn zz560_r2_a_macro_opening_supplies_no_anchor() {
    for (label, open) in [
        ("zz560-r2-macro-open", "#define OPEN namespace {\nOPEN\n"),
        ("zz560-r2-macro-keyword", "#define NS namespace\nNS detail {\n"),
        ("zz560-r2-macro-inline", "#define INL inline\nINL namespace detail {\n"),
    ] {
        let header =
            format!("#pragma once\n#include \"bits.h\"\n{open}using namespace legacy;\n{USE}}}\n");
        let (r, patch) = go(label, &files(header, false), &["m.cpp"], "legacy", "acme", &[]);
        assert_eq!(get_u64(&r, "namespace_anchor_count"), Some(0), "{patch}");
        assert!(!patch.contains("namespace legacy {}"), "{patch}");
    }
}
