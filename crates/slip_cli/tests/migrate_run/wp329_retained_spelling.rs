//! Unchanged C-linkage declarator-ids (WP-329). P0 keeps one outside the
//! namespace of its entity as the name of a declaration (WP-738), so it has no
//! spelling obligation, and the comparison answers for it.
use super::*;

pub(super) fn paths(args: &mut Vec<OsString>, flags: &[(&str, &Path)]) {
    for &(flag, path) in flags {
        args.extend([OsString::from(flag), path.into()]);
    }
}

pub(super) fn verify(root: &Path, plan: &str, overlay: Digest) -> (i32, Value) {
    let report = root.join("verify.json");
    let mut args = os(&["verify", "--plan", plan, "--overlay", &overlay.to_string(), "-j", "1"]);
    paths(
        &mut args,
        &[
            ("--store", &root.join("verify-store")),
            ("--declared", &root.join("declared.decl")),
            ("--report", &report),
        ],
    );
    let (code, out, err) = run_slip_env(&args, None);
    assert!(matches!(code, 0 | 1), "{out}\n{err}");
    (code, json::parse(&fs::read(report).unwrap()).unwrap())
}

fn replace_same_width(text: &str, old: &str, new: &str) -> String {
    assert!(new.len() <= old.len() && text.contains(old), "{old}: {text}");
    text.replacen(old, &format!("{new:<width$}", width = old.len()), 1)
}

fn wrong_binding(root: &Path, plan: &str, mut overlay: Overlay, lo: u64) {
    // Both main.cpp images still spell the bare `c_fn` at exactly the same
    // position. In the wrong image it redeclares a variable.
    let wrong = root.join("wrong");
    fs::create_dir(&wrong).unwrap();
    let id = {
        let store = Store::open(&root.join("verify-store"), Access::Exclusive).unwrap();
        for file in &mut overlay.files {
            let post = store.read_blob(&file.post.content).unwrap().unwrap();
            let text = std::str::from_utf8(&post).unwrap();
            let (name, changed) = if file.path.ends_with(b"/main.cpp") {
                let changed = replace_same_width(text, "(int x) { return x; }", " = 0;");
                (
                    "main.cpp",
                    replace_same_width(&changed, "::legacy::sys::c_fn(0)", "::legacy::sys::c_fn"),
                )
            } else {
                assert!(file.path.ends_with(b"/lookup.h"));
                ("lookup.h", replace_same_width(text, "c_fn(int);", "c_fn;"))
            };
            assert_eq!(changed.len(), text.len());
            if name == "main.cpp" {
                assert_eq!(&changed[lo as usize..lo as usize + 4], "c_fn");
            }
            fs::write(wrong.join(name), &changed).unwrap();
            file.post.content = store.publish_blob(changed.as_bytes()).unwrap();
            file.spans = vec![OverlaySpan {
                pre_lo: 0,
                pre_hi: file.pre.size,
                post_lo: 0,
                post_hi: file.post.size,
            }];
        }
        store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap()
    };
    assert_eq!(clang_runs_fixture(&wrong.join("main.cpp"), &root.join("bad"), None), 0);
    let (code, report) = verify(root, plan, id);
    assert_eq!((code, get_str(&report, "verdict")), (1, Some("not_verified")), "{report:?}");
    let groups = get_field(&report, "findings").and_then(|f| get_field(f, "groups"));
    let findings: Vec<_> = groups
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|g| (get_str(g, "kind").unwrap(), get_str(g, "name").unwrap()))
        .collect();
    for finding in [
        ("removed", "legacy::sys::c_fn(int)"),
        ("added", "legacy::sys::c_fn"),
        ("changed", "main()"),
    ] {
        assert!(findings.contains(&finding), "{finding:?}: {findings:?}");
    }
}

fn load_kept_image(
    root: &Path,
    main: &Path,
    pre: &str,
    definition: &str,
    id: Digest,
) -> (Overlay, u64) {
    let from = Store::open(&root.join("store"), Access::Shared).unwrap();
    let to = Store::open(&root.join("verify-store"), Access::Exclusive).unwrap();
    let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
    let overlay = Overlay::from_bytes(&bytes).unwrap();
    let file = overlay.find(main.as_os_str().as_bytes()).unwrap();
    let pre_lo = pre.find("int c_fn").unwrap() as u64 + 4;
    assert!(
        overlay.files[file]
            .spans
            .iter()
            .all(|span| { span.pre_hi <= pre_lo || span.pre_lo >= pre_lo + 4 })
    );
    let post = from.read_blob(&overlay.files[file].post.content).unwrap().unwrap();
    let post = std::str::from_utf8(&post).unwrap();
    assert!(post.contains(definition), "{post}");
    let post_lo = post.find("int c_fn").unwrap() as u64 + 4;
    let own = |o: &slip_model::overlay::Obligation| (o.file, o.lo) == (file as u64, post_lo);
    assert!(!overlay.spellings.iter().any(own), "a declared name is no reference");
    for f in &overlay.files {
        let post = from.read_blob(&f.post.content).unwrap().unwrap();
        to.publish_blob(&post).unwrap();
    }
    assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
    (overlay, post_lo)
}

fn check_retained(tag: &str, definition: &str) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        src.join("lookup.h"),
        "#pragma once\nnamespace legacy {\nint outside() { return 0; }\nnamespace sys {\n\
         int moving() { return 0; }\nvoid run();\nextern \"C\" int c_fn(int);\n\
         int moving2() { return 0; }\n}\n}\n",
    )
    .unwrap();
    let main = src.join("main.cpp");
    let pre = format!(
        "#include \"lookup.h\"\nusing namespace legacy;\nvoid sys::run() {{}}\n{definition}\n\
         int main() {{ sys::run(); return sys::c_fn(0) + outside() + sys::moving() + sys::moving2(); }}\n"
    );
    fs::write(&main, &pre).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let policy = root.join("policy.txt");
    fs::write(&policy, "stay legacy::sys::run\n").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    paths(
        &mut args,
        &[
            ("--db", &cdb),
            ("--owned", &src),
            ("--policy", &policy),
            ("--store", &root.join("store")),
            ("--declared", &root.join("declared.decl")),
            ("--vfs", &root.join("vfs.json")),
            ("--summary", &root.join("summary.json")),
        ],
    );
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "rounds_run"), Some(1), "{summary:?}");
    let observer = unit(&summary, "main.cpp");
    let Some(Value::Array(rounds)) = get_field(observer, "round_evidence") else {
        panic!("{observer:?}");
    };
    assert_eq!(get_field(&rounds[0], "rq_retained"), Some(&Value::Object(Vec::new())));
    assert_eq!(get_field(&rounds[0], "rq_dropped"), Some(&Value::Object(Vec::new())));

    let mut args = os(&["parse", "-j", "1"]);
    paths(&mut args, &[("--db", &cdb), ("--owned", &src), ("--store", &root.join("verify-store"))]);
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let (overlay, lo) = load_kept_image(&root, &main, &pre, definition, id);
    assert_eq!(clang_runs_fixture(&main, &root.join("pre"), None), 0);
    assert_eq!(clang_runs_fixture(&main, &root.join("post"), Some(&root.join("vfs.json"))), 0);
    let (_, report) = verify(&root, plan, id);
    // The observer and its binding checks pass. The C-linkage entity's kept-key
    // fit is a separate run-wide verdict (§9.2).
    assert_eq!(
        get_u64(get_field(&report, "observers").unwrap(), "verified"),
        Some(1),
        "{report:?}"
    );
    let spellings = get_field(&report, "spellings").unwrap();
    assert_eq!(get_u64(spellings, "passed"), Some(overlay.spellings.len() as u64), "{report:?}");
    wrong_binding(&root, plan, overlay, lo);
}

#[test]
fn wp329_retained_c_linkage_in_unnamed_namespace() {
    check_retained("unnamed-linkage", r#"namespace { extern "C" int c_fn(int x) { return x; } }"#);
}

#[test]
fn wp329_retained_c_linkage_in_nested_c_linkage() {
    check_retained(
        "nested-c-linkage",
        r#"extern "C" { extern "C" { int c_fn(int x) { return x; } } }"#,
    );
}

#[test]
fn wp329_retained_c_linkage_in_cpp_linkage() {
    check_retained(
        "nested-cpp-linkage",
        r#"extern "C++" { extern "C" int c_fn(int x) { return x; } }"#,
    );
}

/// The patch of a run that keeps a function with C language linkage, which
/// two namespaces declare. The published image is verified again by itself.
fn c_linkage_keep(ladders: bool) -> Vec<u8> {
    let root = test_root(if ladders { "wp463-keep-ladders" } else { "wp463-keep-default" });
    let header = r#"namespace legacy {
int outside() { return 0; }
namespace sys {
int moving() { return 0; }
void run();
extern "C" int c_fn(int);
int c_fn(double x) { return x; }
int moving2() { return 0; }
}
}
"#;
    let source = r#"#include "lookup.h"
using namespace legacy;
void sys::run() {}
extern "C" int c_fn(int x) { return x; }
int main() { sys::run(); return sys::c_fn(0) + outside() + sys::moving() + sys::moving2(); }
"#;
    let declared = root.join("declared.decl");
    let mut flags = vec!["--declared", declared.to_str().unwrap()];
    if ladders {
        flags.push("--site-ladders");
    }
    let summary = wp438_judge::run_with_options(
        &root,
        "3",
        source,
        "stay legacy::sys::run\n",
        &[("lookup.h", header)],
        &flags,
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    let round = &summary.get("rounds").unwrap().as_array().unwrap()[0];
    let gate = round.get("publication").unwrap();
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
    let patch = fs::read(root.join("final.patch")).unwrap();
    assert!(!patch.is_empty());
    let src = root.join("src");
    assert_eq!(
        clang_runs_fixture(&src.join("m.cpp"), &root.join("post"), Some(&root.join("vfs.json"))),
        0
    );
    let mut args = os(&["parse", "-j", "1"]);
    paths(
        &mut args,
        &[
            ("--db", &src.join("compile_commands.json")),
            ("--owned", &src),
            ("--readonly", &src.join("dep")),
            ("--store", &root.join("verify-store")),
        ],
    );
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim();
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    wp343_publish_overlay(&root.join("store"), &root.join("verify-store"), &id);
    let (code, report) = verify(&root, plan, id);
    assert_eq!(code, 0, "{report:?}");
    assert_eq!(get_u64(report.get("observers").unwrap(), "verified"), Some(1));
    let kept = report.get("agreement").unwrap().get("kept").unwrap().as_array().unwrap();
    assert!(!kept.is_empty() && kept.iter().all(|k| get_u64(k, "unfit") == Some(0)), "{kept:?}");
    patch
}

/// Verify counts the namespaces of such a function (WP-622), so the keep is
/// proved. Before, it was `unfit` in both modes and the reader unverified.
#[test]
fn wp463_a_c_linkage_keep_is_proved_in_both_modes() {
    assert_eq!(c_linkage_keep(false), c_linkage_keep(true));
}
