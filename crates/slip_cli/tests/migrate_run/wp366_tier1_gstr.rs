//! Names written in a stringized macro argument, end to end (WP-366,
//! `spec/landed/migrate/WP-366.md`): `slip migrate run` respells each where it
//! is written (tier 1), and `slip verify --overlay` accepts the image. The
//! changed string is proved by G-str (`spec/digest.md` §9), which reads the
//! overlay's spans and spelled obligations, so these cases verify the
//! overlay, not two trees (where `Relax.edits` is empty and a changed string
//! is always `changed`). Each edit is one spelled piece over the whole name
//! (one obligation per site), which is what makes it markable (condition 5).
use super::*;

/// Google Test's assertion macros as LLVM 19.1.7 vendors them (WP-365).
const GTEST_LLVM19: &str = include_str!("../gstr/gtest_llvm19.h");

/// Runs `slip migrate run` (`legacy` to `acme`) over `main.cpp` and the gtest
/// fixture, then `slip verify --overlay` over its last overlay; returns the
/// post image of `main.cpp`, the overlay, and the verify report.
fn migrate_and_verify(tag: &str, main: &str) -> (String, Overlay, Value) {
    migrate_and_verify_with(tag, main, &[], None)
}

/// [`migrate_and_verify`] with more source files beside `main.cpp` and a
/// policy.
fn migrate_and_verify_with(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    policy: Option<&str>,
) -> (String, Overlay, Value) {
    let (root, src, cdb, summary) = migrate_t1(tag, main, files, policy);
    let main_path = src.join("main.cpp");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    // WP-382 (M-0): the macro line counts the respelled arguments as tier-1 macro
    // edits, none at tier 2, and nothing held or `pin none`.
    let line = ["macro_edited_t1", "macro_edited_t2", "macro_held", "macro_pin_none"]
        .map(|k| get_u64(&summary, k).unwrap_or_else(|| panic!("{tag}: no {k}: {summary:?}")));
    assert!(line[0] >= 1 && line[1..] == [0, 0, 0], "{tag}: {line:?}");

    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [("--db", &cdb), ("--owned", &src), ("--store", &verify_store)] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();

    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let (overlay, post) = {
        let from = Store::open(&root.join("store"), Access::Shared).unwrap();
        let to = Store::open(&verify_store, Access::Exclusive).unwrap();
        let bytes = from.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        for f in &overlay.files {
            to.publish_blob(&from.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
        }
        assert_eq!(to.publish_object(Object::Overlay, &bytes).unwrap(), id);
        let file = overlay.find(main_path.as_os_str().as_bytes()).unwrap();
        let post = from.read_blob(&overlay.files[file].post.content).unwrap().unwrap();
        (overlay, String::from_utf8(post).unwrap())
    };

    let report = root.join("verify.json");
    let mut args = os(&["verify", "--plan", &plan, "--overlay", &id.to_string(), "-j", "1"]);
    for (flag, path) in [
        ("--store", &verify_store),
        ("--declared", &root.join("declared.decl")),
        ("--report", &report),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert!(matches!(code, 0 | 1), "{tag}: {out}\n{err}");
    (post, overlay, json::parse(&fs::read(report).unwrap()).unwrap())
}

/// WP-405: the `slip migrate run` of [`migrate_and_verify_with`] is refused by
/// `held`'s Kiln refusal (see [`held_by_kiln`]): no tier-1 edit is made.
fn held_t1(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    policy: Option<&str>,
    held: Held,
) -> bool {
    let summary = migrate_t1(tag, main, files, policy).3;
    assert_eq!(get_u64(&summary, "macro_edited_t1"), Some(0), "{tag}: {summary:?}");
    held_by_kiln(tag, &summary, held)
}

/// The `slip migrate run` of [`migrate_and_verify_with`]: the scratch root, the
/// sources, the compilation database and the run's summary.
fn migrate_t1(
    tag: &str,
    main: &str,
    files: &[(&str, &str)],
    policy: Option<&str>,
) -> (case_scratch::Scratch, PathBuf, PathBuf, Value) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("gtest_llvm19.h"), GTEST_LLVM19).unwrap();
    for (rel, text) in files {
        fs::write(src.join(rel), text).unwrap();
    }
    fs::write(src.join("main.cpp"), main).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["main.cpp"]);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    if let Some(policy) = policy {
        let path = root.join("policy");
        fs::write(&path, policy).unwrap();
        args.extend([OsString::from("--policy"), path.into()]);
    }
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    (root, src, cdb, summary)
}

/// The image holds each of `want`, is `verified` with every spelled
/// obligation passed, and the main file's edits are each one spelled piece
/// (one obligation per edit, `spec/landed/migrate/WP-366.md` §3).
fn assert_t1_overlay_verified(tag: &str, main: &str, want: &[&str]) {
    assert_report_verified(tag, migrate_and_verify(tag, main), want);
}

/// The checks of [`assert_t1_overlay_verified`] on a run's result.
fn assert_report_verified(tag: &str, run: (String, Overlay, Value), want: &[&str]) {
    let (post, overlay, report) = run;
    for w in want {
        assert!(post.contains(w), "{tag}: `{w}` not in\n{post}");
    }
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}: {report:?}\n{post}");
    let spellings = get_field(&report, "spellings").unwrap();
    assert_eq!(get_u64(spellings, "passed"), Some(overlay.spellings.len() as u64), "{tag}");
    // The changed strings are G-str's, not unchanged text.
    let strings = get_field(&report, "strings").unwrap_or_else(|| panic!("{tag}: {report:?}"));
    assert!(get_u64(strings, "changed").is_some_and(|n| n >= 1), "{tag}: {strings:?}");
}

const PRELUDE: &str = "#include \"gtest_llvm19.h\"\nnamespace testing { namespace internal {\ntemplate <typename T1, typename T2>\nAssertionResult EqHelper::Compare(const char *, const char *, const T1 &lhs, const T2 &rhs) { return AssertionResult(lhs == rhs); }\n} }\n";

/// Design A1, A2 and A5 (`ASSERT_EQ`, `EXPECT_EQ`): the argument forwarded
/// through two or three invocations before `#v1` / `#v2` stringizes it.
///
/// WP-405: held by Kiln WP-5161 (group 4): the name's landing is stringized,
/// so Kiln refuses its spelling (`LandingStringized`); its unit is pinned and
/// nothing moves.
#[test]
fn wp366_t1_gtest_eq_overlay_verified() {
    let main = format!(
        "{PRELUDE}namespace legacy {{ namespace fs {{ inline int current_path(int x) {{ return x; }} enum perms {{ all_all = 0777 }}; }} inline unsigned long long xxHash64(int x) {{ return x; }} }}\nvoid check(int x, int p) {{\n  ASSERT_EQ(legacy::fs::current_path(x), 0);\n  ASSERT_EQ(legacy::fs::perms::all_all, p);\n  EXPECT_EQ(0xef46db3751d8e999U, legacy::xxHash64(x));\n}}\n"
    );
    if held_t1("wp366-gtest-eq", &main, &[], None, WP5161) {
        return;
    }
    assert_t1_overlay_verified(
        "wp366-gtest-eq",
        &main,
        &[
            "ASSERT_EQ(acme::fs::current_path(x), 0);",
            "ASSERT_EQ(acme::fs::perms::all_all, p);",
            "EXPECT_EQ(0xef46db3751d8e999U, acme::xxHash64(x));",
        ],
    );
}

/// Design A3 (`EXPECT_TRUE(isa<vfs::P>(x))`): two names in one stringized
/// argument, two marked runs.
///
/// WP-405: held by Kiln WP-5161 (group 4): the name's landing is stringized,
/// so Kiln refuses its spelling (`LandingStringized`); its unit is pinned and
/// nothing moves.
#[test]
fn wp366_t1_expect_true_template_arg_overlay_verified() {
    let main = format!(
        "{PRELUDE}namespace legacy {{ namespace vfs {{ struct ProxyFileSystem {{}}; }} template <class T> bool isa(int x) {{ return x > 0; }} }}\nvoid check(int x) {{ EXPECT_TRUE(legacy::isa<legacy::vfs::ProxyFileSystem>(x)); }}\n"
    );
    if held_t1("wp366-expect-true-targ", &main, &[], None, WP5161) {
        return;
    }
    assert_t1_overlay_verified(
        "wp366-expect-true-targ",
        &main,
        &["EXPECT_TRUE(acme::isa<acme::vfs::ProxyFileSystem>(x));"],
    );
}

/// A name inside an invocation nested in the stringized argument
/// (`EXPECT_TRUE(LLVM_LIKELY(legacy::x))`).
///
/// WP-405: held by Kiln WP-5161 (group 4): the name's landing is stringized,
/// so Kiln refuses its spelling (`LandingStringized`); its unit is pinned and
/// nothing moves.
#[test]
fn wp366_t1_invocation_nested_in_arg_overlay_verified() {
    let main = format!(
        "{PRELUDE}namespace legacy {{ inline bool x = true; }}\nvoid check() {{ EXPECT_TRUE(LLVM_LIKELY(legacy::x)); }}\n"
    );
    if held_t1("wp366-nested-in-arg", &main, &[], None, WP5161) {
        return;
    }
    assert_t1_overlay_verified(
        "wp366-nested-in-arg",
        &main,
        &["EXPECT_TRUE(LLVM_LIKELY(acme::x));"],
    );
}

/// Review of WP-366, F1, the legal variant (`relocate_render`'s
/// `rq_t1_raised_keep_stringized_is_edited`): `names.def`'s `NAME(dep_anchor)`
/// lands in `legacy::stays` (kept), through a `NAME` that stringizes it, and in
/// the moving `legacy::local_mover`; rule 3 raises the keep to rung 3, and the
/// string in `stays` changes. G-str proves it by overlay.
///
/// WP-405: held by Kiln (`NoEvidence`, not yet a request): Kiln refuses the
/// raised keep's spelling in `names.def`.
#[test]
fn wp366_t1_raised_keep_stringized_overlay_verified() {
    let def = "NAME(dep_anchor)\n";
    let main = "namespace legacy {\nint dep_anchor();\n#define NAME(n) inline int stays(int k) { const char *s = #n; (void)s; return n() + k; }\n#include \"names.def\"\n#undef NAME\n}\nnamespace legacy {\ninline int local_mover() { return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }\n}\nint legacy::dep_anchor() { return 1; }\nint main() { return legacy::stays(1) + legacy::local_mover() - 3; }\n";
    let tag = "wp366-raised-keep-stringized";
    let policy = Some("stay legacy::dep_anchor\nstay legacy::stays\n");
    if held_t1(tag, main, &[("names.def", def)], policy, NO_EVIDENCE) {
        return;
    }
    let run = migrate_and_verify_with(
        tag,
        main,
        &[("names.def", def)],
        Some("stay legacy::dep_anchor\nstay legacy::stays\n"),
    );
    let (_, overlay, _) = &run;
    assert!(
        overlay.files.iter().any(|f| f.path.ends_with(b"names.def")),
        "{tag}: names.def not in the overlay"
    );
    assert_report_verified(tag, run, &["acme::local_mover()"]);
}
