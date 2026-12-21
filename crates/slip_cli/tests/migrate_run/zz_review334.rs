//! Review probes for WP-496 (zz: not permanent).
use super::*;

fn zz334_run(root: &Path, files: &[(&str, &str)], tus: &[&str]) -> (i32, String, Value) {
    zz334_run_ro(root, files, tus, None)
}

fn zz334_run_ro(
    root: &Path,
    files: &[(&str, &str)],
    tus: &[&str],
    readonly: Option<PathBuf>,
) -> (i32, String, Value) {
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (k, p) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--store", root.join("store")),
        ("--summary", root.join("summary")),
        ("--patch", root.join("patch")),
    ] {
        args.push(k.into());
        args.push(p.into());
    }
    if let Some(ro) = readonly {
        args.push("--readonly".into());
        args.push(ro.into());
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let bytes = fs::read(root.join("summary")).unwrap_or_else(|_| panic!("{out} {err}"));
    (code, out, json::parse(&bytes).unwrap())
}

const A: &str = "namespace legacy { int x; struct S { int m; void f(); }; }\n\
namespace other { int q; }\nint g;\nnamespace legacy::inner { int r; }\n\
namespace legacy { static int file_local; }\n";
const BAD: &str = "namespace legacy { int missing;\n";

/// The fold-error count (survey rows) must count the same owned units under
/// `--from` as the fold does on the same healthy reader.
#[test]
fn zz334_fold_error_owned_count_matches_the_fold() {
    let healthy = test_root("zz334-healthy");
    let (code, _, h) = zz334_run(&healthy, &[("a.cpp", A)], &["a.cpp"]);
    assert_eq!(code, 0);
    let c = h.get("stayer_census").unwrap();
    let n_fold = get_u64(c, "movers").unwrap() + get_u64(c, "stayers").unwrap();
    let failed = test_root("zz334-failed");
    let (code, out, f) =
        zz334_run(&failed, &[("a.cpp", A), ("bad.cpp", BAD)], &["a.cpp", "bad.cpp"]);
    assert_eq!(code, 1);
    assert_eq!(get_str(&f, "stop_reason"), Some("fold_error"));
    let n_survey = get_u64(f.get("stayer_census").unwrap(), "stayers").unwrap();
    eprintln!("zz334: fold owned {n_fold}, survey owned {n_survey}; {out}");
    assert_eq!(n_survey, n_fold);
    assert!(out.contains(&format!("moved 0/{n_fold} (fold_error)")), "{out}");
}

/// Every reader failed: no evidence, an empty population, pct null.
#[test]
fn zz334_fold_error_without_any_facts_is_an_empty_population() {
    let root = test_root("zz334-allbad");
    let (code, out, s) = zz334_run(&root, &[("bad.cpp", BAD)], &["bad.cpp"]);
    eprintln!("zz334 allbad: code {code} {out}");
    assert_eq!(get_str(&s, "stop_reason"), Some("fold_error"));
    let c = s.get("stayer_census").unwrap();
    assert_eq!((get_u64(c, "movers"), get_u64(c, "stayers")), (Some(0), Some(0)));
    assert_eq!(c.get("moved_pct"), Some(&Value::Null));
    assert_eq!(strs(s.get("sides").unwrap(), "movers").len(), 0);
}

/// A read-only dependency under `--from` is not an owned unit: the
/// fold-error survey count must leave it out, as the fold does.
#[test]
fn zz334_fold_error_survey_leaves_out_read_only_dependencies() {
    let run = |tag: &str, bad: bool| {
        let root = test_root(tag);
        let dep = root.join("dep");
        fs::create_dir(&dep).unwrap();
        fs::write(dep.join("ro.h"), "#pragma once\nnamespace legacy { inline int dep() { return 1; } }\n")
            .unwrap();
        let a = "#include \"../dep/ro.h\"\nnamespace legacy { int x; int y() { return dep(); } }\n";
        let mut files = vec![("a.cpp", a)];
        let mut tus = vec!["a.cpp"];
        if bad {
            files.push(("bad.cpp", BAD));
            tus.push("bad.cpp");
        }
        let (code, out, s) = zz334_run_ro(&root, &files, &tus, Some(dep));
        (code, out, s, root)
    };
    let (code, _, h, _r1) = run("zz334-dep-healthy", false);
    assert_eq!(code, 0);
    let c = h.get("stayer_census").unwrap();
    let n_fold = get_u64(c, "movers").unwrap() + get_u64(c, "stayers").unwrap();
    let (code, out, f, _r2) = run("zz334-dep-failed", true);
    assert_eq!(code, 1, "{out}");
    assert_eq!(get_str(&f, "stop_reason"), Some("fold_error"));
    let n_survey = get_u64(f.get("stayer_census").unwrap(), "stayers").unwrap();
    eprintln!("zz334 dep: fold owned {n_fold}, survey owned {n_survey}");
    assert_eq!(n_fold, 2);
    assert_eq!(n_survey, n_fold);
}
