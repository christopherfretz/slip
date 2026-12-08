//! Review probes for WP-351 (review 89). Each fixture runs `migrate run`, then
//! Clang on every post-image and `slip verify`, and records all three without
//! stopping at the first failure, so a wrong answer (verify accepts, Clang or a
//! `static_assert` on a lookup rejects) is visible as such.
use super::*;

struct ZzRun {
    patch: String,
    report: Value,
    summary: Value,
    clang: Vec<(String, bool, String)>,
}

fn zz_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> ZzRun {
    let root = test_root(&format!("zz351-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let clangxx = oracle::oracle();
    let cdb = write_cdb(&src, clangxx.as_command_word(), tus);
    let migrate_store = root.join("migrate-store");
    let verify_store = root.join("verify-store");
    let (patch, vfs, decl, summary, report) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("verify-report.json"),
    );
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &migrate_store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: migrate run: {out}\n{err}");
    let patch_text = fs::read_to_string(&patch).unwrap_or_default();
    let mut clang = Vec::new();
    for tu in tus {
        let output = clangxx
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(format!("-I{}", src.display()))
            .arg("-ivfsoverlay")
            .arg(&vfs)
            .arg(src.join(tu))
            .output()
            .unwrap();
        clang.push((
            (*tu).to_owned(),
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--store", &verify_store),
        ("--owned", &src),
        ("--readonly", &dep),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    let Some(ov_hex) = get_str(&summary, "overlay") else {
        // No image (the run refused): nothing for Clang or verify to judge.
        return ZzRun { patch: patch_text, report: Value::Null, summary, clang };
    };
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    {
        let mstore = Store::open(&migrate_store, Access::Shared).unwrap();
        let ov_bytes = mstore.read_object(Object::Overlay, &ov_id).unwrap().unwrap();
        let ov = Overlay::from_bytes(&ov_bytes).unwrap();
        let vstore = Store::open(&verify_store, Access::Exclusive).unwrap();
        for f in &ov.files {
            if f.post.content != f.pre.content {
                vstore.publish_blob(&mstore.read_blob(&f.post.content).unwrap().unwrap()).unwrap();
            }
        }
        vstore.publish_object(Object::Overlay, &ov_bytes).unwrap();
    }
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    let report_v = if ids.is_empty() {
        Value::Null
    } else {
        let selection = root.join("verify-observers");
        fs::write(&selection, ids.join("\n")).unwrap();
        let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
        args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
        for (flag, path) in [
            ("--store", verify_store.as_path()),
            ("--declared", &decl),
            ("--harness-selection", &selection),
            ("--report", &report),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
        json::parse(&fs::read(&report).unwrap()).unwrap()
    };
    ZzRun { patch: patch_text, report: report_v, summary, clang }
}

/// Prints the run and fails when verify accepts an image Clang rejects (WA).
fn zz_no_wrong_answer(tag: &str, r: &ZzRun) {
    let verdict = if r.report == Value::Null { None } else { get_str(&r.report, "verdict") };
    eprintln!("== {tag}\n{}\nverdict {verdict:?}\nclang {:?}\nsummary {:?}", r.patch, r.clang, r.summary);
    let clang_ok = r.clang.iter().all(|c| c.1);
    assert!(
        clang_ok || verdict != Some("verified"),
        "{tag}: WRONG ANSWER: verify accepts an image Clang rejects: {:?}\n{}",
        r.clang,
        r.patch
    );
}

/// The read-only part: a stayer `pick(short)` in `legacy::sys`.
const ZZ_DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace sys {\nint stays_sys();\nshort pick(short);\n}\n}\n";

/// Attack (1), hiding: a relative directive inside an opening of the root that
/// moves (`Chrono.cpp`'s shape: `namespace llvm { using namespace sys; }`).
/// Before, `legacy::sys`'s members appear in `legacy` (the nearest namespace
/// enclosing both), beside the owned `legacy::pick(long)`, and `pick(short(1))`
/// picks the stayer `legacy::sys::pick(short)`. In the image the opening is
/// `acme`, the stayers' directive `using namespace ::legacy::sys;` makes them
/// appear in the global namespace, where `acme::pick(long)` hides them.
#[test]
fn zz_wp351_relative_directive_in_a_moving_opening_hides_a_stayer_overload() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        long pick(long);\nnamespace sys { int moving_sys(); }\n}\n";
    let r = zz_run(
        "in-ns-hiding",
        &[
            ("dep/keep.h", ZZ_DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy {\nusing namespace sys;\n\
                 int owned_fn() { return 1; }\nlong pick(long) { return 1; }\n\
                 namespace sys { int moving_sys() { return 2; } }\n\
                 int user() {\n\
                 static_assert(sizeof(pick(short(1))) == sizeof(short));\n\
                 return stays_sys() + moving_sys() + int(pick(short(1)));\n}\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("in-ns-hiding", &r);
}

/// The same with the directive's target spelled from the root
/// (`using namespace legacy::sys;`), WP-343's pair: whether the hiding predates
/// WP-351.
#[test]
fn zz_wp351_root_spelled_directive_in_a_moving_opening_hides_a_stayer_overload() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        long pick(long);\nnamespace sys { int moving_sys(); }\n}\n";
    let r = zz_run(
        "in-ns-hiding-rooted",
        &[
            ("dep/keep.h", ZZ_DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy {\nusing namespace ::legacy::sys;\n\
                 int owned_fn() { return 1; }\nlong pick(long) { return 1; }\n\
                 namespace sys { int moving_sys() { return 2; } }\n\
                 int user() {\n\
                 static_assert(sizeof(pick(short(1))) == sizeof(short));\n\
                 return stays_sys() + moving_sys() + int(pick(short(1)));\n}\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("in-ns-hiding-rooted", &r);
}

/// The reverse: the stayer is in `legacy` directly and the mover in
/// `legacy::sys`: inside the moved opening the stayer `legacy::pick` is no
/// longer found by lookup at all.
#[test]
fn zz_wp351_relative_directive_in_a_moving_opening_moving_overload() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nlong pick(long);\n\
        namespace sys {\nint stays_sys();\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); short pick(short); }\n}\n";
    let r = zz_run(
        "in-ns-moving-overload",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy {\nusing namespace sys;\n\
                 int owned_fn() { return 1; }\n\
                 namespace sys { int moving_sys() { return 2; } short pick(short) { return 3; } }\n\
                 int user() {\n\
                 static_assert(sizeof(pick(short(1))) == sizeof(short));\n\
                 static_assert(sizeof(pick(1L)) == sizeof(long));\n\
                 return stays_sys() + moving_sys() + int(pick(short(1))) + int(pick(1L));\n}\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("in-ns-moving-overload", &r);
}

/// A relative follower at block scope (`FileOutputBuffer.cpp`'s
/// `using namespace sys::fs;` in a function body), after a translation-unit
/// `using namespace legacy;`.
#[test]
fn zz_wp351_relative_directive_at_block_scope() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace sys {\n\
        int stays_sys();\nnamespace fs { int stays_fs(); long pick(long); }\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { namespace fs { int moving_fs(); short pick(short); } }\n}\n";
    let r = zz_run(
        "block",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace sys { namespace fs { int moving_fs() { return 3; } short pick(short) { return 4; } } } }\n\
                 int user() {\nusing namespace sys::fs;\n\
                 static_assert(sizeof(pick(short(1))) == sizeof(short));\n\
                 static_assert(sizeof(pick(1L)) == sizeof(long));\n\
                 return owned_fn() + dep_anchor() + stays_fs() + moving_fs();\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("block", &r);
}

/// A relative follower inside a namespace that is not the root
/// (`namespace app { using namespace sys; }`), after a translation-unit
/// `using namespace legacy;`, with an `app` overload that hides before and after.
#[test]
fn zz_wp351_relative_directive_in_another_namespace() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); long pick(long); }\n}\n";
    let r = zz_run(
        "app",
        &[
            ("dep/keep.h", ZZ_DEP),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace sys { int moving_sys() { return 2; } long pick(long) { return 3; } } }\n\
                 namespace app {\nusing namespace sys;\n\
                 int user() {\n\
                 static_assert(sizeof(pick(short(1))) == sizeof(short));\n\
                 static_assert(sizeof(pick(1L)) == sizeof(long));\n\
                 return owned_fn() + stays_sys() + moving_sys();\n}\n}\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("app", &r);
}

/// A relative follower whose nominee is found through a directive nested in the
/// root (`namespace legacy { using namespace impl; }`, `sys` declared in
/// `legacy::impl`): Kiln's nominee is `legacy::impl::sys`, so the rooted target
/// must name that path, not `::legacy::sys`.
#[test]
fn zz_wp351_relative_target_found_through_a_nested_directive() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace impl {\n\
        namespace sys { int stays_sys(); }\n}\nusing namespace impl;\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace impl { namespace sys { int moving_sys(); } }\n}\n";
    let r = zz_run(
        "nested-directive",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace impl { namespace sys { int moving_sys() { return 2; } } } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("nested-directive", &r);
}

/// A relative follower whose nominee is a member of an inline namespace of the
/// root (`legacy::v1::sys`, `v1` inline).
#[test]
fn zz_wp351_relative_target_in_an_inline_namespace() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\ninline namespace v1 {\n\
        namespace sys { int stays_sys(); }\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        inline namespace v1 { namespace sys { int moving_sys(); } }\n}\n";
    let r = zz_run(
        "inline",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 inline namespace v1 { namespace sys { int moving_sys() { return 2; } } } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("inline", &r);
}

/// The convergence rule's header case: both directives in a header, one
/// includer with a stayer's operator declarator Kiln does not certify through
/// `legacy`'s pair (so it walks with that pair not written), the other with no
/// declarator (so it writes the pair). The header's insertion is contested
/// between the includers; the run must converge without a wrong answer.
#[test]
fn zz_wp351_uncertified_declarator_unpairs_a_header_pair_one_includer_writes() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let r = zz_run(
        "unpair-header",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n"),
            (
                "a.cpp",
                "#include \"uses.h\"\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace detail { int moving_detail() { return 2; } } }\n\
                 Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n",
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    zz_no_wrong_answer("unpair-header", &r);
    // Every image compiles (main: both do; the header is kept as written).
    assert!(r.clang.iter().all(|c| c.1), "{:?}\n{}", r.clang, r.patch);
}

/// An uncertified declarator written through the rooted follower itself
/// (`Big fs::operator+`, `fs` found through `using namespace sys;`): the
/// follower's pair is not written, so it is kept relative, where `sys` would
/// find both `legacy::sys` and `acme::sys` through the first pair.
#[test]
fn zz_wp351_uncertified_declarator_through_the_rooted_follower() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace sys {\nint stays_sys();\n\
        namespace fs {\nstruct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); namespace fs { int moving_fs(); } }\n}\n";
    let r = zz_run(
        "unpair-rooted",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace sys;\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace sys { int moving_sys() { return 2; } namespace fs { int moving_fs() { return 3; } } } }\n\
                 fs::Big fs::operator+(const fs::Big &a, long b) { return fs::Big{a.v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys() + fs::moving_fs() + (fs::Big{1} + 2).v; }\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("unpair-rooted", &r);
    assert_eq!(get_str(&r.summary, "stop_reason"), Some("refusal_free"), "{:?}", r.summary);
}

/// The same without a relative follower: a header's lone
/// `using namespace legacy;`, one includer with the uncertified declarator
/// `Big detail::operator+` (`detail` found through it), the other with none.
#[test]
fn zz_wp351_uncertified_declarator_unpairs_a_lone_header_pair() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace detail { int moving_detail(); }\n}\n";
    let r = zz_run(
        "unpair-lone-header",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\n"),
            (
                "a.cpp",
                "#include \"uses.h\"\n\
                 namespace legacy { int owned_fn() { return 1; } \
                 namespace detail { int moving_detail() { return 2; } } }\n\
                 detail::Big detail::operator+(const detail::Big &a, long b) { return detail::Big{a.v + int(b)}; }\n\
                 int user() { return owned_fn() + dep_anchor() + detail::moving_detail() + (detail::Big{1} + 2).v; }\n",
            ),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return owned_fn() + dep_anchor(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    zz_no_wrong_answer("unpair-lone-header", &r);
    assert!(r.clang.iter().all(|c| c.1), "{:?}\n{}", r.clang, r.patch);
}

// ---- Round 2: the unpaired pair's keep claim at its insertion site ----

const R2_DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
    struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
const R2_OWN: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace detail { int moving_detail(); }\n}\n";
const R2_DEFS: &str = "namespace legacy { int owned_fn() { return 1; } \
    namespace detail { int moving_detail() { return 2; } } }\n";
const R2_OPERATOR: &str =
    "Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n";

fn r2_a(include: &str) -> String {
    format!(
        "{include}{R2_DEFS}{R2_OPERATOR}\
         int user() {{ return owned_fn() + dep_anchor() + moving_detail() + (Big{{1}} + 2).v; }}\n"
    )
}

fn r2_converged(tag: &str, r: &ZzRun) {
    zz_no_wrong_answer(tag, r);
    assert!(r.clang.iter().all(|c| c.1), "{tag}: {:?}\n{}", r.clang, r.patch);
    assert_eq!(get_str(&r.summary, "stop_reason"), Some("refusal_free"), "{tag}: {:?}", r.summary);
}

/// The header has no include guard and the unpairing includer includes it
/// twice: two declarations of each directive at one file site in one unit.
#[test]
fn zz_r2_unguarded_header_included_twice_by_the_unpairing_includer() {
    let a = r2_a("#include \"uses.h\"\n#include \"uses.h\"\n");
    let r = zz_run(
        "r2-twice",
        &[
            ("dep/keep.h", R2_DEP),
            ("own.h", R2_OWN),
            ("uses.h", "#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n"),
            ("a.cpp", a.as_str()),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    r2_converged("r2-twice", &r);
}

/// Two of three includers unpair, the middle one writes the pair.
#[test]
fn zz_r2_two_of_three_includers_unpair() {
    let a = r2_a("#include \"uses.h\"\n");
    let c = "#include \"uses.h\"\nBig detail::operator+(const Big &a, int b) { return Big{a.v + b}; }\n\
             int user3() { return owned_fn() + dep_anchor(); }\n";
    let dep = R2_DEP.replace(
        "Big operator+(const Big &a, long b);",
        "Big operator+(const Big &a, long b);\nBig operator+(const Big &a, int b);",
    );
    let r = zz_run(
        "r2-two-of-three",
        &[
            ("dep/keep.h", dep.as_str()),
            ("own.h", R2_OWN),
            ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n"),
            ("a.cpp", a.as_str()),
            ("b.cpp", "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n"),
            ("c.cpp", c),
        ],
        &["a.cpp", "b.cpp", "c.cpp"],
    );
    r2_converged("r2-two-of-three", &r);
}

/// The writing includer reaches a mover only through the pair, one the
/// unpairing includer never names (`extra`), and an independent directive in
/// the same header (`using namespace legacy::other;`, spelled from the root)
/// that both includers pair: only the contested pair's subjects are pinned.
#[test]
fn zz_r2_writer_only_mover_and_an_independent_header_pair() {
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\nint extra();\n\
        namespace detail { int moving_detail(); }\nnamespace other { int moving_other(); }\n}\n";
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n\
        namespace other { int stays_other(); }\n}\n";
    let a = format!(
        "#include \"uses.h\"\n{R2_DEFS}{R2_OPERATOR}\
         namespace legacy {{ namespace other {{ int moving_other() {{ return 4; }} }} }}\n\
         int user() {{ return owned_fn() + dep_anchor() + moving_detail() + moving_other() + stays_other() + (Big{{1}} + 2).v; }}\n"
    );
    let b = "#include \"uses.h\"\nnamespace legacy { int extra() { return 3; } }\n\
             int user2() { return extra() + moving_detail() + moving_other() + stays_other(); }\n";
    let r = zz_run(
        "r2-writer-only",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "uses.h",
                "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n\
                 using namespace legacy::other;\n",
            ),
            ("a.cpp", a.as_str()),
            ("b.cpp", b),
        ],
        &["a.cpp", "b.cpp"],
    );
    r2_converged("r2-writer-only", &r);
}

/// F2 (review 89 r1): the alias of the follower is declared inside the root
/// namespace (`namespace legacy { namespace ls = sys; }`), so it is found as
/// `legacy::ls` from `::`; the rooted target must not be written through it.
#[test]
fn zz_r2_relative_target_through_an_alias_inside_the_root() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace sys { int stays_sys(); }\n}\n";
    let own = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
        namespace sys { int moving_sys(); }\nnamespace ls = sys;\n}\n";
    let r = zz_run(
        "r2-alias-in-root",
        &[
            ("dep/keep.h", dep),
            ("own.h", own),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\nusing namespace ls;\n\
                 namespace legacy { int owned_fn() { return 1; } namespace sys { int moving_sys() { return 2; } } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_sys() + moving_sys(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    zz_no_wrong_answer("r2-alias-in-root", &r);
    assert!(!r.patch.contains("using namespace ::legacy::ls"), "{}", r.patch);
    assert!(r.clang.iter().all(|c| c.1), "{:?}\n{}", r.clang, r.patch);
}
