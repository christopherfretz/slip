//! The nested rule `--from outer::legacy --to outer::acme` end to end
//! (`docs/wp/WP-394.md`; design breadth plan §4.2, the `nested-*` family): a
//! multi-component `--from` renames its last component in place, and every
//! other component of a written name is kept. Each case is one translation
//! unit of a shared run with its own names, so one `migrate run` judges many
//! shapes; each image is compared byte for byte, compiled by real `clang++`
//! through the overlay, and every observer is verified by `slip verify`.
//! The refusals of the family (capture of the new name) are in
//! `crates/slip_refactor/tests/relocate_refusals.rs`, the survey's readers of
//! the rule in `tests/transform/migrate/nested-survey-readers` and
//! `crates/slip_refactor/tests/relocate_survey.rs`.
use super::*;

const FROM: &str = "outer::legacy";
const TO: &str = "outer::acme";

/// One `migrate run` of `files` under `--from outer::legacy --to outer::acme`
/// (`--to` given), `dep/` read-only when present, the rest owned.
struct NestedRun {
    status: i32,
    stderr: String,
    summary: Value,
    vfs: PathBuf,
    src: PathBuf,
    root: case_scratch::Scratch,
    cdb: PathBuf,
    decl: PathBuf,
    migrate_store: PathBuf,
    patch: String,
}

fn nested_run(
    tag: &str,
    to: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
) -> NestedRun {
    nested_run_with(tag, to, files, tus, policy, &ONE_PASS)
}

/// [`nested_run`] with `options` for the search.
fn nested_run_with(
    tag: &str,
    to: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    policy: &str,
    options: &[&str],
) -> NestedRun {
    let root = test_root(&format!("wp394-{tag}"));
    let src = root.join("src");
    for (path, text) in files {
        let file = src.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let (patch, vfs, decl, summary, store) = (
        root.join("final.patch"),
        root.join("vfs.json"),
        root.join("declared.decl"),
        root.join("summary.json"),
        root.join("migrate-store"),
    );
    let mut args = os(&["migrate", "run", "--from", FROM, "--to", to, "-j", "1"]);
    args.extend(os(options));
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--store", &store),
        ("--patch", &patch),
        ("--vfs", &vfs),
        ("--declared", &decl),
        ("--summary", &summary),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    if src.join("dep").is_dir() {
        args.extend([OsString::from("--readonly"), src.join("dep").into()]);
    }
    if !policy.is_empty() {
        let pf = root.join("policy.txt");
        fs::write(&pf, policy).unwrap();
        args.extend([OsString::from("--policy"), pf.into()]);
    }
    let (status, out, stderr) = run_slip_env(&args, Some("1"));
    let summary = match fs::read(&summary) {
        Ok(bytes) => json::parse(&bytes).unwrap(),
        Err(e) => panic!("{tag}: no summary ({e}): {out}\n{stderr}"),
    };
    let patch = fs::read_to_string(&patch).unwrap_or_default();
    NestedRun { status, stderr, summary, vfs, src, root, cdb, decl, migrate_store: store, patch }
}

impl NestedRun {
    /// The image of `file` (a path relative to the sources) in the overlay, or
    /// its text on disk when the overlay leaves it alone.
    fn image(&self, file: &str) -> String {
        let overlay = json::parse(&fs::read(&self.vfs).unwrap()).unwrap();
        let Some(Value::Array(roots)) = get_field(&overlay, "roots") else {
            panic!("missing overlay roots");
        };
        let path = self.src.join(file);
        let (dir, name) = (path.parent().unwrap(), path.file_name().unwrap());
        let entry = roots
            .iter()
            .filter(|r| get_str(r, "name").is_some_and(|n| Path::new(n) == dir))
            .filter_map(|r| match get_field(r, "contents") {
                Some(Value::Array(files)) => Some(files),
                _ => None,
            })
            .flatten()
            .find(|e| get_str(e, "name").is_some_and(|n| n == name.to_str().unwrap()));
        match entry {
            Some(e) => fs::read_to_string(get_str(e, "external-contents").unwrap()).unwrap(),
            None => fs::read_to_string(path).unwrap(),
        }
    }

    /// The run is refusal free with `plan_state` for its plan, every TU is
    /// edited and compiles, every image is as `expect` says (the unlisted
    /// files are unchanged), and `slip verify` verifies every observer.
    fn assert_verified(&self, tag: &str, plan_state: &str, tus: &[&str], expect: &[(&str, &str)]) {
        assert_eq!(self.status, 0, "{tag}: {}", self.stderr);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{tag}");
        assert_eq!(get_str(&self.summary, "plan_state"), Some(plan_state), "{tag}");
        for (file, text) in expect {
            assert_eq!(self.image(file), *text, "{tag}: {file}\n{}", self.patch);
        }
        wp343_compile_image(tag, &self.src, &self.vfs, tus, &self.patch);
        let Some(Value::Array(units)) = get_field(&self.summary, "units") else {
            panic!("{tag}: units")
        };
        let ids: Vec<_> = units.iter().map(|u| get_str(u, "observer").unwrap()).collect();
        for unit in units {
            assert_eq!(get_field(unit, "edited"), Some(&Value::Bool(true)), "{tag}: {unit:?}");
        }
        assert_eq!(ids.len(), tus.len(), "{tag}");
        // `slip verify` over a fresh parse of the pre-image, as the corpus runs it.
        let verify_store = self.root.join("verify-store");
        let mut args = os(&["parse", "-j", "1"]);
        for (flag, path) in
            [("--db", self.cdb.as_path()), ("--store", &verify_store), ("--owned", &self.src)]
        {
            args.extend([flag.into(), path.into()]);
        }
        if self.src.join("dep").is_dir() {
            args.extend([OsString::from("--readonly"), self.src.join("dep").into()]);
        }
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
        let ov_id = Digest::from_hex(get_str(&self.summary, "overlay").unwrap()).unwrap();
        wp343_publish_overlay(&self.migrate_store, &verify_store, &ov_id);
        let selection = self.root.join("verify-observers");
        fs::write(&selection, ids.join("\n")).unwrap();
        let report = self.root.join("verify-report.json");
        let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
        args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
        for (flag, path) in [
            ("--store", verify_store.as_path()),
            ("--declared", &self.decl),
            ("--harness-selection", &selection),
            ("--report", &report),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
        let report = json::parse(&fs::read(&report).unwrap()).unwrap();
        wp343_verified(tag, &report, &self.patch);
    }
}

/// The shapes that move whole, each with its own names, and the unit that holds
/// it (`a` or `b`; the using-directives and using-declarations are in `b`, so
/// they reach none of the other shapes).
const SHAPES: &[(&str, &str, &str)] = &[
    // Both openings of the nested chain, and the fully qualified and rooted
    // names: only `legacy` is respelled, `outer` and `::` are kept.
    (
        "a", // openings
        "namespace outer {\nnamespace legacy {\nstruct T1 { int v = 2; };\ninline int f1() { return 1; }\n}\n}\n\
         int u1() { ::outer::legacy::T1 t; return outer::legacy::f1() + ::outer::legacy::f1() + t.v; }\n",
        "namespace outer {\nnamespace acme {\nstruct T1 { int v = 2; };\ninline int f1() { return 1; }\n}\n}\n\
         int u1() { ::outer::acme::T1 t; return outer::acme::f1() + ::outer::acme::f1() + t.v; }\n",
    ),
    // The nested opening form: the second component of one token run.
    (
        "a", // form
        "namespace outer::legacy {\ninline int f2() { return 1; }\n}\nint u2() { return outer::legacy::f2(); }\n",
        "namespace outer::acme {\ninline int f2() { return 1; }\n}\nint u2() { return outer::acme::f2(); }\n",
    ),
    // The renamed component as the first identifier of a relative name, in the
    // parent and in a sibling of the renamed namespace.
    (
        "a", // relative
        "namespace outer {\nnamespace legacy {\ninline int f3() { return 1; }\n}\n\
         namespace other3 {\ninline int g3() { return legacy::f3(); }\n}\n\
         inline int h3() { return legacy::f3() + other3::g3(); }\n}\nint u3() { return outer::h3(); }\n",
        "namespace outer {\nnamespace acme {\ninline int f3() { return 1; }\n}\n\
         namespace other3 {\ninline int g3() { return acme::f3(); }\n}\n\
         inline int h3() { return acme::f3() + other3::g3(); }\n}\nint u3() { return outer::h3(); }\n",
    ),
    // A partly qualified name through a namespace below the renamed one, and
    // one found through a function-scope directive for the parent.
    (
        "a", // partly
        "namespace outer {\nnamespace legacy {\nnamespace sub4 { inline int k4() { return 3; } }\n\
         inline int f4() { return sub4::k4(); }\n}\ninline int g4() { return legacy::sub4::k4(); }\n}\n\
         int u4() { using namespace outer; return legacy::sub4::k4() + outer::g4() + outer::legacy::f4(); }\n",
        "namespace outer {\nnamespace acme {\nnamespace sub4 { inline int k4() { return 3; } }\n\
         inline int f4() { return sub4::k4(); }\n}\ninline int g4() { return acme::sub4::k4(); }\n}\n\
         int u4() { using namespace outer; return acme::sub4::k4() + outer::g4() + outer::acme::f4(); }\n",
    ),
    // Relative using-directives, at namespace scope in the parent and in a
    // function.
    (
        "b", // dir-relative
        "namespace outer {\nnamespace legacy {\ninline int f5() { return 1; }\ninline int k5() { return 2; }\n}\n\
         using namespace legacy;\ninline int g5() { return f5(); }\n}\n\
         int u5() { using namespace outer::legacy; return outer::g5() + outer::f5() + k5(); }\n",
        "namespace outer {\nnamespace acme {\ninline int f5() { return 1; }\ninline int k5() { return 2; }\n}\n\
         using namespace acme;\ninline int g5() { return f5(); }\n}\n\
         int u5() { using namespace outer::acme; return outer::g5() + outer::f5() + k5(); }\n",
    ),
    // A qualified using-directive at file scope.
    (
        "b", // dir-qualified
        "namespace outer {\nnamespace legacy {\ninline int f6() { return 1; }\n}\n}\n\
         using namespace outer::legacy;\nint u6() { return f6(); }\n",
        "namespace outer {\nnamespace acme {\ninline int f6() { return 1; }\n}\n}\n\
         using namespace outer::acme;\nint u6() { return f6(); }\n",
    ),
    // Using-declarations, relative in the parent and qualified at file scope.
    (
        "b", // using-decl
        "namespace outer {\nnamespace legacy {\ninline int f7() { return 1; }\n}\nusing legacy::f7;\n}\n\
         using outer::legacy::f7;\nint u7() { return f7() + outer::f7(); }\n",
        "namespace outer {\nnamespace acme {\ninline int f7() { return 1; }\n}\nusing acme::f7;\n}\n\
         using outer::acme::f7;\nint u7() { return f7() + outer::f7(); }\n",
    ),
    // ADL through a moved type finds the moved function: the call is kept.
    (
        "a", // adl
        "namespace outer {\nnamespace legacy {\nstruct T8 {};\ninline int touch8(T8) { return 1; }\n}\n}\n\
         int u8() { outer::legacy::T8 t; return touch8(t); }\n",
        "namespace outer {\nnamespace acme {\nstruct T8 {};\ninline int touch8(T8) { return 1; }\n}\n}\n\
         int u8() { outer::acme::T8 t; return touch8(t); }\n",
    ),
    // A macro body spelling the renamed component relative to the parent: the
    // body is respelled, rooted.
    (
        "a", // macro
        "namespace outer {\nnamespace legacy {\ninline int f9() { return 1; }\n}\n\
         #define CALL_F9() legacy::f9()\ninline int g9() { return CALL_F9(); }\n}\nint u9() { return outer::g9(); }\n",
        "namespace outer {\nnamespace acme {\ninline int f9() { return 1; }\n}\n\
         #define CALL_F9() ::outer::acme::f9()\ninline int g9() { return CALL_F9(); }\n}\nint u9() { return outer::g9(); }\n",
    ),
    // A third level below the renamed namespace, opened in both forms.
    (
        "a", // third
        "namespace outer {\nnamespace legacy {\nnamespace deep10 { inline int h10() { return 4; } }\n}\n}\n\
         namespace outer::legacy::deep10 { inline int k10() { return h10() + 1; } }\n\
         int u10() { return outer::legacy::deep10::h10() + outer::legacy::deep10::k10(); }\n",
        "namespace outer {\nnamespace acme {\nnamespace deep10 { inline int h10() { return 4; } }\n}\n}\n\
         namespace outer::acme::deep10 { inline int k10() { return h10() + 1; } }\n\
         int u10() { return outer::acme::deep10::h10() + outer::acme::deep10::k10(); }\n",
    ),
    // Out-of-line definitions qualified through the rule.
    (
        "a", // out-of-line
        "namespace outer {\nnamespace legacy {\nint f11();\nstruct C11 { int m(); };\n}\n}\n\
         int outer::legacy::f11() { return 1; }\nint outer::legacy::C11::m() { return f11(); }\n\
         int u11() { return outer::legacy::C11().m(); }\n",
        "namespace outer {\nnamespace acme {\nint f11();\nstruct C11 { int m(); };\n}\n}\n\
         int outer::acme::f11() { return 1; }\nint outer::acme::C11::m() { return f11(); }\n\
         int u11() { return outer::acme::C11().m(); }\n",
    ),
    // The parent's own members stay where they are and are found as before.
    (
        "a", // parent-member
        "namespace outer {\ninline int keep12() { return 5; }\nnamespace legacy {\ninline int f12() { return keep12(); }\n}\n\
         inline int g12() { return legacy::f12() + keep12(); }\n}\nint u12() { return outer::g12() + outer::keep12(); }\n",
        "namespace outer {\ninline int keep12() { return 5; }\nnamespace acme {\ninline int f12() { return keep12(); }\n}\n\
         inline int g12() { return acme::f12() + keep12(); }\n}\nint u12() { return outer::g12() + outer::keep12(); }\n",
    ),
    // Namespaces of the same last name elsewhere (a root `legacy`, a sibling
    // `outer::other13::legacy`) are not the rule's: nothing of them changes.
    (
        "a", // homonyms
        "namespace legacy { inline int z13() { return 7; } }\nnamespace outer {\nnamespace legacy {\ninline int f13() { return 1; }\n}\n\
         namespace other13 {\nnamespace legacy { inline int y13() { return 8; } }\ninline int g13() { return legacy::y13(); }\n}\n\
         inline int h13() { return legacy::f13() + ::legacy::z13(); }\n}\n\
         int u13() { return legacy::z13() + outer::h13() + outer::other13::g13() + outer::legacy::f13(); }\n",
        "namespace legacy { inline int z13() { return 7; } }\nnamespace outer {\nnamespace acme {\ninline int f13() { return 1; }\n}\n\
         namespace other13 {\nnamespace legacy { inline int y13() { return 8; } }\ninline int g13() { return legacy::y13(); }\n}\n\
         inline int h13() { return acme::f13() + ::legacy::z13(); }\n}\n\
         int u13() { return legacy::z13() + outer::h13() + outer::other13::g13() + outer::acme::f13(); }\n",
    ),
];

/// A header both units include, one naming the rule from the root and one
/// relative to the parent.
const SHARED_H: &str =
    "#pragma once\nnamespace outer {\nnamespace legacy {\ninline int f15() { return 1; }\n}\n}\n";
const SHARED_H_POST: &str =
    "#pragma once\nnamespace outer {\nnamespace acme {\ninline int f15() { return 1; }\n}\n}\n";
const USE_A: (&str, &str) =
    ("int a15() { return outer::legacy::f15(); }\n", "int a15() { return outer::acme::f15(); }\n");
const USE_B: (&str, &str) = (
    "namespace outer { int b15() { return legacy::f15(); } }\n",
    "namespace outer { int b15() { return acme::f15(); } }\n",
);

/// The text of unit `tu` before (`post` false) or after the run: the shared
/// header's include, its use of the header, then its shapes in order.
fn unit_text(tu: &str, post: bool) -> String {
    let (pre_use, post_use) = if tu == "a" { USE_A } else { USE_B };
    let mut text = format!("#include \"shared.h\"\n{}", if post { post_use } else { pre_use });
    for (_, pre, after) in SHAPES.iter().filter(|(t, _, _)| *t == tu) {
        text.push_str(if post { after } else { pre });
    }
    text
}

/// WP-394: every shape of [`SHAPES`] and a header shared by both units move
/// whole under the nested rule; clang accepts each image and verify verifies
/// every observer.
#[test]
fn wp394_nested_rule_shapes_move_and_verify() {
    let (a, b) = (unit_text("a", false), unit_text("b", false));
    let files = [("shared.h", SHARED_H), ("a.cpp", a.as_str()), ("b.cpp", b.as_str())];
    let tus = ["a.cpp", "b.cpp"];
    let run = nested_run("shapes", TO, &files, &tus, "");
    let (a, b) = (unit_text("a", true), unit_text("b", true));
    let expect = [("shared.h", SHARED_H_POST), ("a.cpp", a.as_str()), ("b.cpp", b.as_str())];
    run.assert_verified("shapes", "complete", &tus, &expect);
}

/// The unit of the second run: stayers named by the policy (wrapped out in
/// both opening forms, and one level down), a destination that already exists
/// in the parent, and owned code beside a read-only header that declares into
/// `outer::legacy`. (An alias to the split namespace is kept for the stayer's
/// uses and verify lists it, `changed`, as under the root rule: pinned by
/// `rq_n2_verify_accepts_correct_split_inline_images` in `slip_refactor`.)
const STAYERS: (&str, &str) = (
    "#include \"dep/keep.h\"\n\
     namespace outer {\nnamespace legacy {\ninline int f16() { return 1; }\ninline int k16() { return 2; }\ninline int g16() { return 3; }\n}\n}\n\
     int u16() { return outer::legacy::f16() + outer::legacy::k16() + outer::legacy::g16(); }\n\
     namespace outer::legacy {\ninline int f17() { return 1; }\ninline int k17() { return 2; }\ninline int g17() { return 3; }\n}\n\
     int u17() { return outer::legacy::f17() + outer::legacy::k17() + outer::legacy::g17(); }\n\
     namespace outer {\nnamespace legacy {\ninline int f18() { return 1; }\nnamespace deep18 {\ninline int k18() { return 2; }\ninline int h18() { return 3; }\n}\n}\n}\n\
     int u18() { return outer::legacy::f18() + outer::legacy::deep18::k18() + outer::legacy::deep18::h18(); }\n\
     namespace outer {\nnamespace acme { inline int e20() { return 6; } }\n\
     inline int g20() { return legacy::f16() + legacy::dep_anchor() + dep_user() + acme::e20(); }\n}\n",
    "#include \"dep/keep.h\"\n\
     namespace outer {\nnamespace acme {\ninline int f16() { return 1; }\n\
     } namespace legacy { inline int k16() { return 2; } } namespace acme {\ninline int g16() { return 3; }\n}\n}\n\
     int u16() { return outer::acme::f16() + outer::legacy::k16() + outer::acme::g16(); }\n\
     namespace outer::acme {\ninline int f17() { return 1; }\n\
     } namespace outer::legacy { inline int k17() { return 2; } } namespace outer::acme {\ninline int g17() { return 3; }\n}\n\
     int u17() { return outer::acme::f17() + outer::legacy::k17() + outer::acme::g17(); }\n\
     namespace outer {\nnamespace acme {\ninline int f18() { return 1; }\nnamespace deep18 {\n\
     }} namespace legacy { namespace deep18 { inline int k18() { return 2; } }} namespace acme { namespace deep18 {\ninline int h18() { return 3; }\n}\n}\n}\n\
     int u18() { return outer::acme::f18() + outer::legacy::deep18::k18() + outer::acme::deep18::h18(); }\n\
     namespace outer {\nnamespace acme { inline int e20() { return 6; } }\n\
     inline int g20() { return acme::f16() + legacy::dep_anchor() + dep_user() + acme::e20(); }\n}\n",
);
const DEP_KEEP: &str = "#pragma once\nnamespace outer {\nnamespace legacy {\nint dep_anchor();\n}\n\
     inline int dep_user() { return legacy::dep_anchor(); }\n}\n";

/// WP-394: what stays under the nested rule stays where it is written, wrapped
/// out of the renamed block, and every name of it keeps its spelling; the rest
/// moves. Clang accepts the image and verify verifies the observer.
#[test]
fn wp394_nested_rule_stayers_aliases_and_read_only_parts_stay() {
    let files = [("dep/keep.h", DEP_KEEP), ("a.cpp", STAYERS.0)];
    let policy =
        "stay outer::legacy::k16()\nstay outer::legacy::k17()\nstay outer::legacy::deep18::k18()\n";
    let run = nested_run("stayers", TO, &files, &["a.cpp"], policy);
    let expect = [("dep/keep.h", DEP_KEEP), ("a.cpp", STAYERS.1)];
    run.assert_verified("stayers", "declared_partial", &["a.cpp"], &expect);
}

/// WP-394 (`spec/migrate.md` §4.6): a `--to` that leaves the parent of a
/// multi-component `--from` is an input error of the fold, `to_parent`: the run
/// stops at the rule, writes no image, and the summary names the kind.
#[test]
fn wp394_to_under_another_parent_is_to_parent() {
    let files =
        [("a.cpp", "namespace outer {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n")];
    let run = nested_run("to-parent", "other::acme", &files, &["a.cpp"], "");
    assert_ne!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("to_parent"), "{}", run.stderr);
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("fold_error"), "{:?}", run.summary);
    assert!(get_str(&run.summary, "overlay").is_none(), "{:?}", run.summary);
    let Some(Value::Array(rounds)) = get_field(&run.summary, "rounds") else { panic!("rounds") };
    assert_eq!(get_str(&rounds[0], "fold_error"), Some("to_parent"), "{:?}", run.summary);
    assert!(run.patch.is_empty(), "{}", run.patch);
}

/// The stay causes of the run's one round: `(arm, name)` with the offset it cites.
fn stay_causes(run: &NestedRun) -> Vec<(String, String, String)> {
    let text = fs::read_to_string(run.migrate_store.join("stay-explain.1")).unwrap();
    text.lines()
        .map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            let at = fields[5].strip_prefix("at=").unwrap().rsplit('@').next().unwrap();
            (fields[1].to_owned(), fields[2].to_owned(), at.to_owned())
        })
        .collect()
}

/// The published declaration keeps exactly the stayers of the published sides, which
/// are the units `stay-explain` names, and the rest moves.
fn assert_sides(run: &NestedRun, stayers: usize, movers: usize) {
    let sides = get_field(&run.summary, "sides").unwrap();
    let keys = |side| -> Vec<_> {
        let keys = get_field(sides, side).and_then(Value::as_array).unwrap();
        keys.iter().map(|k| Digest::from_hex(k.as_str().unwrap()).unwrap()).collect()
    };
    let kept = keys("stayers");
    assert_eq!((kept.len(), keys("movers").len()), (stayers, movers), "{sides:?}");
    assert_eq!(Declared::from_bytes(&fs::read(&run.decl).unwrap()).unwrap().kept(), kept);
    let text = fs::read_to_string(run.migrate_store.join("stay-explain.1")).unwrap();
    let mut named: Vec<_> =
        text.lines().map(|l| Digest::from_hex(l.split('\t').nth(3).unwrap()).unwrap()).collect();
    named.sort_unstable();
    assert_eq!(named, kept, "{text}");
}

/// WP-568: with ladders on, a stay in a nested-name opening. The declaration that `x`
/// and `y` share keeps its opening, so `y` is held with `x`; `b` is a declaration of its
/// own beside the stayer `a` and moves. The sides and the published declaration say so,
/// and verify accepts that declaration for the image.
#[test]
fn wp568_ladders_hold_what_a_nested_name_opening_keeps() {
    let (pre, post) = (
        "namespace outer::legacy { int x, y; }\n\
         namespace outer::legacy { int a; int b; }\n\
         int use() { return outer::legacy::y + outer::legacy::b; }\n",
        "namespace outer::legacy { int x, y; }\n\
         namespace outer::acme { } namespace outer::legacy { int a; } namespace outer::acme { int b; }\n\
         int use() { return outer::legacy::y + outer::acme::b; }\n",
    );
    let policy = "stay outer::legacy::x\nstay outer::legacy::a\n";
    let run =
        nested_run_with("ladders", TO, &[("a.cpp", pre)], &["a.cpp"], policy, &["--site-ladders"]);
    run.assert_verified("ladders", "complete", &["a.cpp"], &[("a.cpp", post)]);
    assert_sides(&run, 3, 1);
    let causes = stay_causes(&run);
    for (arm, name) in [("stay_not_honoured", "y"), ("policy", "x"), ("policy", "a")] {
        let name = format!("outer::legacy::{name}");
        assert!(causes.iter().any(|(a, n, _)| (a.as_str(), n) == (arm, &name)), "{causes:?}");
    }
}

/// WP-568: `T` is in two nested-name openings, each kept for the macro line it shares
/// with a stayer and its sibling. The hold of `T` has the refusal of the first opening
/// and cites its root: the component that the rule names, not the parent before it.
#[test]
fn wp568_a_nested_name_hold_cites_the_component_the_rule_names() {
    let source = "#define D1 int x1; int y1;\n#define D2 int x2; int y2;\n\
                  namespace outer::legacy { D1 struct T {}; }\n\
                  namespace outer::legacy { D2 struct T; }\n\
                  namespace outer::legacy { int spare; }\n";
    let policy = "stay outer::legacy::x1\nstay outer::legacy::x2\n";
    let files = [("a.cpp", source)];
    let run = nested_run_with("cited", TO, &files, &["a.cpp"], policy, &["--site-ladders"]);
    let post = source.replace("legacy { int spare", "acme { int spare");
    run.assert_verified("cited", "complete", &["a.cpp"], &[("a.cpp", &post)]);
    assert_sides(&run, 5, 1);
    let first = source.find("legacy").unwrap().to_string();
    let cited = ("stay_not_honoured".to_owned(), "outer::legacy::T".to_owned(), first);
    let causes = stay_causes(&run);
    assert!(causes.contains(&cited), "{causes:?}");
}

/// WP-568: ladders do not admit a `--to` under another parent. Nothing is published:
/// no image, no declaration, and every unit is on the staying side.
#[test]
fn wp568_ladders_keep_to_parent_an_input_error() {
    let files = [("a.cpp", "namespace outer::legacy { int x, y; }\n")];
    let policy = "stay outer::legacy::x\n";
    let run = nested_run_with(
        "ladders-to-parent",
        "other::acme",
        &files,
        &["a.cpp"],
        policy,
        &["--site-ladders"],
    );
    assert_ne!(run.status, 0, "{}", run.stderr);
    assert!(run.stderr.contains("to_parent"), "{}", run.stderr);
    assert_eq!(get_str(&run.summary, "stop_reason"), Some("fold_error"), "{:?}", run.summary);
    assert!(get_str(&run.summary, "overlay").is_none(), "{:?}", run.summary);
    assert!(run.patch.is_empty() && !run.decl.exists(), "{}", run.patch);
    let sides = get_field(&run.summary, "sides").unwrap();
    let side = |name| get_field(sides, name).and_then(Value::as_array).unwrap().len();
    assert_eq!((side("stayers"), side("movers")), (2, 0), "{sides:?}");
}
