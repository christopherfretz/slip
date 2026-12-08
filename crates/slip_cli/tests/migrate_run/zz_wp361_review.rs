//! Review probes for WP-361 (the root directive's pair kept through a kept or
//! block directive written from the global namespace).
use super::*;

/// What one end-to-end run gave: the patch, each TU's Clang result on its
/// post-image (`None` when it compiled), the verify report and the summary.
struct Probe {
    patch: String,
    clang: Vec<(String, Option<String>)>,
    report: Value,
    summary: Value,
}

impl Probe {
    fn clang_ok(&self) -> bool {
        self.clang.iter().all(|(_, e)| e.is_none())
    }
    fn verdict(&self) -> Option<&str> {
        get_str(&self.report, "verdict")
    }
    fn show(&self, tag: &str) -> String {
        format!(
            "{tag}\n--- patch\n{}\n--- clang {:?}\n--- verdict {:?}\n--- report {:?}\n--- summary {:?}",
            self.patch,
            self.clang,
            self.verdict(),
            self.report,
            self.summary
        )
    }
    /// The wrong-answer gate: verify never accepts an image Clang rejects.
    fn assert_no_wrong(&self, tag: &str) {
        let shown = self.show(tag);
        println!("{shown}");
        assert!(!(self.verdict() == Some("verified") && !self.clang_ok()), "WRONG: {shown}");
    }
}

/// As `wp343_run_edited`, but Clang's rejection of a post-image is recorded, not
/// asserted, so verify's verdict on it can be read.
fn probe_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> Probe {
    let root = test_root(&format!("zz361-{tag}"));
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
        let e = (!output.status.success())
            .then(|| String::from_utf8_lossy(&output.stderr).into_owned());
        clang.push(((*tu).to_owned(), e));
    }
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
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
    let Some(ov_hex) = get_str(&summary, "overlay") else {
        return Probe { patch: patch_text, clang, report: Value::Null, summary };
    };
    let ov_id = Digest::from_hex(ov_hex).unwrap();
    wp343_publish_overlay(&migrate_store, &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units
        .iter()
        .filter(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .map(|unit| get_str(unit, "observer").unwrap())
        .collect();
    if ids.is_empty() {
        return Probe { patch: patch_text, clang, report: Value::Null, summary };
    }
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
    let report = json::parse(&fs::read(&report).unwrap()).unwrap();
    Probe { patch: patch_text, clang, report, summary }
}

const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); char pick(int); }\n}\n}\n";
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n\nint stays_yaml();\n\n}\n}\n";
/// `legacy::sys::fs` keeps a part on each side, and its `pick` overload set is
/// split: `pick(int)` stays, `pick(long)` moves.
const OWN_FS: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
    namespace sys { namespace fs { int moving_fs(); long pick(long); } }\n}\n";
const DEFS_FS: &str = "namespace legacy { int owned_fn() { return 1; } \
    namespace sys { namespace fs { int moving_fs() { return 3; } long pick(long l) { return l; } } } }\n";

/// Attack (1), overloads: shape (b) whose block directive's split nominee holds
/// an overload set split across the sides. Through the rooted
/// `using namespace ::legacy::sys::fs;` only the stayers' `pick(int)` is
/// visible; `pick(1L)` must still pick the mover's `pick(long)`.
#[test]
fn zz_wp361_block_directive_split_overload_static() {
    let p = probe_run(
        "split-overload",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_FS),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
                     {DEFS_FS}\
                     namespace {{ struct W {{ int f() {{ using namespace sys::fs; \
                     static_assert(sizeof(pick(1L)) == sizeof(long), \"long\"); \
                     static_assert(sizeof(pick(1)) == sizeof(char), \"int\"); \
                     return stays_fs() + moving_fs(); }} }}; }}\n\
                     int user() {{ return owned_fn() + dep_anchor() + stays_sys() + W().f(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    p.assert_no_wrong("split-overload");
}

/// The same with no `static_assert`: `pick(1L)`'s binding is only visible to
/// verify. A rooted block directive that leaves `pick` as written binds it to
/// `pick(int)` silently; verify must not accept that.
#[test]
fn zz_wp361_block_directive_split_overload_silent() {
    let p = probe_run(
        "split-overload-silent",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_FS),
            (
                "a.cpp",
                &format!(
                    "#include \"own.h\"\nusing namespace legacy;\nusing namespace legacy::sys;\n\
                     {DEFS_FS}\
                     namespace {{ struct W {{ long f() {{ using namespace sys::fs; \
                     return pick(1L) + stays_fs() + moving_fs(); }} }}; }}\n\
                     long user() {{ return owned_fn() + dep_anchor() + stays_sys() + W().f(); }}\n"
                ),
            ),
        ],
        &["a.cpp"],
    );
    p.assert_no_wrong("split-overload-silent");
    let rooted = p.patch.contains("using namespace ::legacy::sys::fs;");
    let respelled = p.patch.contains("::acme::sys::fs::pick(1L)");
    assert!(
        !(rooted && !respelled && p.verdict() == Some("verified")),
        "WRONG (silent): {}",
        p.show("split-overload-silent")
    );
}

/// Attack (4), header convergence: `uses.h`'s `using namespace yaml;` is a kept
/// follower in `a.cpp` (through `using namespace legacy;`, written from the root)
/// and nominates `legacy::inner::yaml` in `b.cpp`, a namespace inside the rule's,
/// so no `keep` of WP-361's foreign kind protects it. `b.cpp`'s `inner_yaml` is
/// declared only there: an image written over `b.cpp`'s meaning does not compile.
#[test]
fn zz_wp361_header_follower_bound_to_another_rule_namespace() {
    let inner = "#pragma once\n#include \"dep/keep.h\"\n\
        namespace legacy { namespace inner { namespace yaml { int inner_yaml(); } } }\n";
    let p = probe_run(
        "inner-binding",
        &[
            ("dep/keep.h", DEP),
            ("dep/inner.h", inner),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
            (
                "b.cpp",
                "#include \"dep/inner.h\"\nusing namespace legacy::inner;\n#include \"uses.h\"\n\
                 int user2() { return inner_yaml(); }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
    p.assert_no_wrong("inner-binding");
    assert!(p.clang_ok(), "b.cpp's meaning written over: {}", p.show("inner-binding"));
}

/// The same, silent: `b.cpp`'s `stays_yaml` is declared in both `legacy::yaml`
/// and `legacy::inner::yaml`, so an image written over `b.cpp`'s meaning
/// compiles and binds `legacy::yaml::stays_yaml`; verify must not accept it.
#[test]
fn zz_wp361_header_follower_bound_to_another_rule_namespace_silent() {
    let inner = "#pragma once\n#include \"dep/keep.h\"\n\
        namespace legacy { namespace inner { namespace yaml { int stays_yaml(); } } }\n";
    let p = probe_run(
        "inner-binding-silent",
        &[
            ("dep/keep.h", DEP),
            ("dep/inner.h", inner),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            (
                "a.cpp",
                "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
                 namespace legacy { int owned_fn() { return 1; } }\n\
                 int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
            ),
            (
                "b.cpp",
                "#include \"dep/inner.h\"\nusing namespace legacy::inner;\n#include \"uses.h\"\n\
                 int user2() { return stays_yaml(); }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
    p.assert_no_wrong("inner-binding-silent");
    let written = p.patch.contains("using namespace ::legacy::yaml;");
    assert!(
        !(written && p.verdict() == Some("verified")),
        "WRONG (silent): {}",
        p.show("inner-binding-silent")
    );
}

/// WP-361's foreign `keep` on a directive in the body of a function that moves:
/// the mover must still move (compare with main).
#[test]
fn zz_wp361_foreign_directive_in_a_moving_body() {
    let dep = "#pragma once\nnamespace other { int o(); }\nnamespace legacy {\nint dep_anchor();\n}\n";
    let p = probe_run(
        "foreign-mover",
        &[
            ("dep/keep.h", dep),
            ("own.h", "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint mover();\n}\n"),
            (
                "a.cpp",
                "#include \"own.h\"\nnamespace legacy { int mover() { using namespace other; return o(); } }\n\
                 int user() { return legacy::mover() + legacy::dep_anchor(); }\n",
            ),
        ],
        &["a.cpp"],
    );
    p.assert_no_wrong("foreign-mover");
    assert!(p.patch.contains("namespace acme"), "{}", p.show("foreign-mover"));
    assert_eq!(p.verdict(), Some("verified"), "{}", p.show("foreign-mover"));
}

/// The same in a header with two includers, both of which move the inline
/// function (a header's text moves once for every includer).
#[test]
fn zz_wp361_foreign_directive_in_a_moving_header_body() {
    let dep = "#pragma once\nnamespace other { int o(); }\nnamespace legacy {\nint dep_anchor();\n}\n";
    let p = probe_run(
        "foreign-mover-hdr",
        &[
            ("dep/keep.h", dep),
            (
                "own.h",
                "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\n\
                 inline int mover() { using namespace other; return o(); }\n}\n",
            ),
            ("a.cpp", "#include \"own.h\"\nint user() { return legacy::mover(); }\n"),
            ("b.cpp", "#include \"own.h\"\nint user2() { return legacy::mover() + legacy::dep_anchor(); }\n"),
        ],
        &["a.cpp", "b.cpp"],
    );
    p.assert_no_wrong("foreign-mover-hdr");
    assert!(p.patch.contains("namespace acme"), "{}", p.show("foreign-mover-hdr"));
}

/// Main's assertions of `wp351_header_pair_contest_pins_only_the_pair_subjects`
/// (WP-351): a header pair one includer withholds for its operator declarator,
/// with more movers in `legacy` than the pair's subjects. On main the plan
/// completes in two rounds; on the head the contest repeats every round until
/// the pin budget refuses the whole plan.
#[test]
fn zz_wp361_header_pair_contest_with_many_movers_converges() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\nnamespace detail {\n\
        struct Big { int v; };\nBig operator+(const Big &a, long b);\n}\n}\n";
    let mut own = String::from(
        "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\
         namespace detail { int moving_detail(); }\n",
    );
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..12 {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    let a = "#include \"uses.h\"\nnamespace legacy { int owned_fn() { return 1; } \
        namespace detail { int moving_detail() { return 2; } } }\n\
        Big detail::operator+(const Big &a, long b) { return Big{a.v + int(b)}; }\n\
        int user() { return owned_fn() + dep_anchor() + moving_detail() + (Big{1} + 2).v; }\n";
    let files = [
        ("dep/keep.h", dep),
        ("own.h", own.as_str()),
        ("uses.h", "#pragma once\n#include \"own.h\"\nusing namespace legacy;\nusing namespace detail;\n"),
        ("a.cpp", a),
        ("b.cpp", "#include \"uses.h\"\nint user2() { return owned_fn() + moving_detail() + dep_anchor(); }\n"),
        ("c.cpp", defs.as_str()),
    ];
    let p = probe_run("many-movers", &files, &["a.cpp", "b.cpp", "c.cpp"]);
    p.assert_no_wrong("many-movers");
    let shown = p.show("many-movers");
    assert_eq!(get_str(&p.summary, "plan_state"), Some("complete"), "{shown}");
    assert!(p.patch.contains("\n-namespace legacy {\n+namespace acme {\n int m0() {"), "{shown}");
}

/// `own.h` with `n` more movers `m0..` in `legacy`, and `c.cpp` defining them.
fn many(own: &str, n: usize) -> (String, String) {
    let mut own = String::from(own.strip_suffix("}\n").unwrap());
    let mut defs = String::from("#include \"own.h\"\nnamespace legacy {\n");
    for i in 0..n {
        writeln!(own, "int m{i}();").unwrap();
        writeln!(defs, "int m{i}() {{ return {i}; }}").unwrap();
    }
    own.push_str("}\n");
    defs.push_str("}\n");
    (own, defs)
}

/// The PR's `wp361_header_follower_bound_elsewhere_by_another_includer_is_contested`
/// (`yaml` is `legacy::yaml` in `a.cpp`, `::yaml` in `b.cpp`) with twelve more
/// movers in `legacy`: the contest must settle and the rest of `legacy` move.
#[test]
fn zz_wp361_foreign_contest_with_many_movers_converges() {
    let (own, defs) = many(OWN_YAML, 12);
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", own.as_str()),
        ("uses.h", "using namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        ("b.cpp", "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n"),
        ("c.cpp", defs.as_str()),
    ];
    let p = probe_run("foreign-many", &files, &["a.cpp", "b.cpp", "c.cpp"]);
    p.assert_no_wrong("foreign-many");
    let shown = p.show("foreign-many");
    assert_eq!(get_str(&p.summary, "plan_state"), Some("complete"), "{shown}");
    assert!(p.patch.contains("+namespace acme {\n int m0() {"), "{shown}");
}

/// The same for `b.cpp` binding `yaml` to `legacy::inner::yaml` (a namespace
/// inside the rule's).
#[test]
fn zz_wp361_inner_contest_with_many_movers_converges() {
    let (own, defs) = many(OWN_YAML, 12);
    let inner = "#pragma once\n#include \"dep/keep.h\"\n\
        namespace legacy { namespace inner { namespace yaml { int inner_yaml(); } } }\n";
    let files = [
        ("dep/keep.h", DEP),
        ("dep/inner.h", inner),
        ("own.h", own.as_str()),
        ("uses.h", "using namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        (
            "b.cpp",
            "#include \"dep/inner.h\"\nusing namespace legacy::inner;\n#include \"uses.h\"\n\
             int user2() { return inner_yaml(); }\n",
        ),
        ("c.cpp", defs.as_str()),
    ];
    let p = probe_run("inner-many", &files, &["a.cpp", "b.cpp", "c.cpp"]);
    p.assert_no_wrong("inner-many");
    let shown = p.show("inner-many");
    assert_eq!(get_str(&p.summary, "plan_state"), Some("complete"), "{shown}");
    assert!(p.patch.contains("+namespace acme {\n int m0() {"), "{shown}");
}

/// The PR's own `wp361_header_follower_bound_elsewhere_by_another_includer_is_contested`
/// fixture, unchanged: `assert_target_contested` reads only round 1's contested
/// count and that the patch lacks `::legacy::yaml`. The plan must still complete
/// (an empty patch from a refused plan passes those checks too).
#[test]
fn zz_wp361_pr_contest_yaml_fixture_completes() {
    let files = [
        ("dep/keep.h", DEP),
        ("own.h", OWN_YAML),
        ("uses.h", "using namespace yaml;\n"),
        (
            "a.cpp",
            "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } }\n\
             int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n",
        ),
        ("b.cpp", "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n"),
    ];
    let p = probe_run("pr-contest-yaml", &files, &["a.cpp", "b.cpp"]);
    p.assert_no_wrong("pr-contest-yaml");
    let shown = p.show("pr-contest-yaml");
    assert_eq!(get_str(&p.summary, "plan_state"), Some("complete"), "{shown}");
    assert!(!p.patch.is_empty(), "{shown}");
}
