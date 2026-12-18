//! Every adopted pin names where it came from, by key (`spec/harness.md` §6.6,
//! the `adopted` lines of `pins-explain.<round>`). A block-level refusal pins units
//! that are not its subject: joined to the site lines by display name, such a pin
//! has no line, though it holds stayers through the stay explanation's chains.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// The rule that refuses this file's directive (`VisibilityArm::name`).
/// The directive's old leg is absent where it stands (the only earlier opening
/// moves) while a later opening stays, so no whole rename is certified.
const DVU_ARM: &str = "old_leg_unrenamed";

/// Runs `slip migrate run` (`legacy` to `acme`) over `files` (`dep/` read-only),
/// with `tus` the translation units; returns the summary, each round's pin
/// explanation, and the last round's stay explanation.
fn adoption_run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (Value, Vec<String>, String) {
    adoption_run_with(tag, files, tus, &[])
}

/// [`adoption_run`] with more `migrate run` arguments; `--publish` stands for the
/// publication outputs (`--patch`, `--vfs`, `--declared` under the case's root),
/// which turn on the publication gate.
fn adoption_run_with(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    extra: &[&str],
) -> (Value, Vec<String>, String) {
    let root = test_root(&format!("pin-adoption-{tag}"));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &root.join("store")),
        ("--summary", &root.join("summary.json")),
        ("--relative-to", &src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    for &arg in extra {
        if arg == "--publish" {
            for (flag, name) in
                [("--patch", "final.patch"), ("--vfs", "vfs.json"), ("--declared", "declared.decl")]
            {
                args.extend([OsString::from(flag), root.join(name).into()]);
            }
        } else {
            args.push(arg.into());
        }
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let n = rounds_of(&summary).len();
    let pins = (1..=n)
        .map(|r| fs::read_to_string(root.join(format!("store/pins-explain.{r}"))).unwrap())
        .collect::<Vec<_>>();
    let stay = fs::read_to_string(root.join(format!("store/stay-explain.{n}"))).unwrap();
    (summary, pins, stay)
}

/// The `adopted` lines of every round, split into columns.
pub(super) fn adopted(pins: &[String]) -> Vec<Vec<String>> {
    pins.iter()
        .flat_map(|t| t.lines())
        .filter(|l| l.starts_with("adopted\t"))
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

/// A late reopening of the directive's namespace in a read-only header makes the
/// directive's visibility unknown (`directive_visibility_unknown`): the one refused
/// site pins both movers it reaches, and its subject is one of them. Each stayer
/// pinned by S6 has an `adopted` line for its key naming the class, the site's
/// subject key and display name, its file and the class's sites; the other mover's
/// own name is no site line's name, so a join by name leaves it unexplained.
#[test]
fn adopted_line_names_the_class_and_subject_of_a_block_level_pin() {
    let files = [
        ("dep/late.h", "namespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "namespace legacy { int moves() { return 1; } int other() { return 3; } }\n\
             using namespace legacy;\n#include \"dep/late.h\"\n\
             int user() { return moves() + other() + stays(); }\n",
        ),
    ];
    let (summary, pins, stay) = adoption_run("dvu", &files, &["a.cpp"]);
    let rows = adopted(&pins);
    let s6: Vec<(String, String)> = stay
        .lines()
        .filter(|l| l.starts_with("S6\tpin\t"))
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[2].to_owned(), c[3].to_owned())
        })
        .collect();
    assert!(!s6.is_empty(), "{stay}\n{summary:?}");
    let site_names: BTreeSet<&str> = pins
        .iter()
        .flat_map(|t| t.lines())
        .filter(|l| l.starts_with("site\t"))
        .map(|l| l.split('\t').nth(6).unwrap())
        .collect();
    assert_eq!(s6.len(), 2, "{stay}");
    let mut subjects = BTreeSet::new();
    let mut unjoined = 0;
    for (name, key) in &s6 {
        let mine: Vec<&Vec<String>> = rows.iter().filter(|r| &r[1] == key).collect();
        assert_eq!(mine.len(), 1, "{name} ({key}): {rows:?}\n{pins:?}");
        let r = mine[0];
        assert_eq!(r.len(), 8, "{r:?}");
        // The class names the rule that refused the directive (its note).
        let arm =
            r[2].strip_prefix("directive_visibility_unknown:").unwrap_or_else(|| panic!("{r:?}"));
        assert_eq!(arm, DVU_ARM, "{r:?}");
        assert_eq!(r[3], "source=site", "{r:?}");
        let subject = r[4].strip_prefix("subject=").unwrap();
        let display = r[5].strip_prefix("name=").unwrap();
        // The subject is a stayer: its name is the stay explanation's for its key.
        assert!(s6.iter().any(|(n, k)| k == subject && n == display), "{r:?}: {s6:?}");
        assert!(site_names.contains(display), "{display}: {site_names:?}");
        subjects.insert(subject.to_owned());
        if !site_names.contains(name.as_str()) {
            assert_ne!(subject, key, "{r:?}");
            unjoined += 1;
        }
        assert!(r[6].starts_with("at=") && r[6].contains("a.cpp@"), "{r:?}");
        assert_eq!(r[7], "sites=1", "{r:?}");
    }
    // One site, one subject, and the other pin is the one a join by name misses.
    assert_eq!(subjects.len(), 1, "{rows:?}");
    assert_eq!(unjoined, 1, "{rows:?}\n{site_names:?}");
    // A key some round adopts is a pin in force: no line names a key twice in one class.
    let mut seen = BTreeSet::new();
    assert!(rows.iter().all(|r| seen.insert((r[1].clone(), r[2].clone()))), "{rows:?}");
}

/// WP-266 (`KnownBitsTest.h`, qualified uses only): a directive in an unnamed
/// namespace reaches only movers, and a read-only header reopens `legacy` after it.
/// WP-266 refused its retarget (it would drop the nomination of the stayers' part)
/// and pinned the movers it reaches. WP-267 pairs it behind an old-root stub Kiln
/// certifies: the run completes refusal-free, with no pin and nothing frozen.
#[test]
fn a_later_staying_opening_pairs_the_directive_behind_a_stub() {
    let (summary, pins, stay) =
        adoption_run("late-opening", &late_opening_files(false), &["a.cpp"]);
    assert!(!stay.lines().any(|l| l.starts_with("S8\t")), "{stay}\n{summary:?}");
    assert!(!stay.lines().any(|l| l.starts_with("S6\tpin\t")), "{stay}");
    assert!(adopted(&pins).is_empty(), "{pins:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(0), "{summary:?}");
}

/// The files of the late-opening shape: `t.h`'s directive at namespace scope, or
/// (`block`) in `f`'s body.
fn late_opening_files(block: bool) -> [(&'static str, &'static str); 4] {
    late_opening(if block { Shape::Block } else { Shape::Reaching })
}

/// Where `t.h`'s directive stands and what it reaches.
#[derive(Clone, Copy)]
enum Shape {
    /// At namespace scope, reaching the movers.
    Reaching,
    /// In `f`'s body.
    Block,
    /// At namespace scope, reaching nothing (`f` names `legacy::APInt` itself).
    Nothing,
}

fn late_opening(shape: Shape) -> [(&'static str, &'static str); 4] {
    let t = if let Shape::Nothing = shape {
        "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;\n\
         inline bool f(legacy::APInt a) { return a.v == 1; }\n}\n"
    } else if let Shape::Block = shape {
        "#pragma once\n#include \"h.h\"\nnamespace {\n\
         inline bool f(legacy::APInt a) { using namespace legacy; return 1ul == a; }\n}\n"
    } else {
        "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;\n\
         inline bool f(APInt a) { return 1ul == a; }\n}\n"
    };
    [
        (
            "h.h",
            "#pragma once\nnamespace legacy { struct APInt { int v; };\n\
             inline bool operator==(unsigned long, const APInt&) { return true; } }\n",
        ),
        ("t.h", t),
        ("dep/late.h", "#pragma once\nnamespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "#include \"t.h\"\n#include \"dep/late.h\"\n\
                   int user() { return f(legacy::APInt{1}) + legacy::stays(); }\n",
        ),
    ]
}

/// WP-266, the same shape with the directive in a block, where a pair would add a
/// statement to a body, so no stub pairs it: U1 refuses its retarget, the mover it
/// reaches (`operator==`; `f` names `legacy::APInt` itself) is an S6 pin with an
/// `adopted` line naming the directive's U1 refusal, and nothing is frozen (S8).
#[test]
fn a_later_staying_opening_pins_the_movers_of_a_block_directive() {
    let (summary, pins, stay) =
        adoption_run("late-opening-block", &late_opening_files(true), &["a.cpp"]);
    assert!(!stay.lines().any(|l| l.starts_with("S8\t")), "{stay}\n{summary:?}");
    let s6: BTreeSet<&str> = stay
        .lines()
        .filter(|l| l.starts_with("S6\tpin\t"))
        .map(|l| l.split('\t').nth(2).unwrap())
        .collect();
    assert_eq!(
        s6,
        BTreeSet::from(["legacy::operator==(unsigned long, const legacy::APInt &)"]),
        "{stay}"
    );
    let rows = adopted(&pins);
    assert_eq!(rows.len(), 1, "{rows:?}");
    for r in &rows {
        assert_eq!(r[2], "directive_visibility_unknown:u1_basis", "{r:?}");
        assert!(r[6].starts_with("at=") && r[6].contains("t.h@"), "{r:?}");
    }
}

/// WP-267, the late-opening shape with a directive that reaches nothing: U1 would
/// retarget it to the movers' part while `dep/late.h` declares the stayers' part
/// after it, a dropped nomination verify rejects. It is refused at plan time
/// instead (`refuse_dropped`): the movers' part it would name is S6 pins, each with
/// an `adopted` line naming the `dropped_nomination` refusal, nothing is frozen,
/// and the run ends with nothing written for verify to reject.
#[test]
fn a_later_staying_opening_refuses_a_retarget_that_reaches_nothing() {
    let (summary, pins, stay) =
        adoption_run("late-opening-nothing", &late_opening(Shape::Nothing), &["a.cpp"]);
    assert!(!stay.lines().any(|l| l.starts_with("S8\t")), "{stay}\n{summary:?}");
    let s6: BTreeSet<&str> = stay
        .lines()
        .filter(|l| l.starts_with("S6\tpin\t"))
        .map(|l| l.split('\t').nth(2).unwrap())
        .collect();
    assert_eq!(
        s6,
        BTreeSet::from([
            "legacy::APInt",
            "legacy::operator==(unsigned long, const legacy::APInt &)"
        ]),
        "{stay}"
    );
    let rows = adopted(&pins);
    assert_eq!(rows.len(), 2, "{rows:?}");
    for r in &rows {
        assert_eq!(r[2], "directive_visibility_unknown:dropped_nomination", "{r:?}");
        assert!(r[6].starts_with("at=") && r[6].contains("t.h@"), "{r:?}");
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(2), "{summary:?}");
}

/// The S6 pins of a stay explanation, display name to key.
fn s6_pins(stay: &str) -> BTreeMap<String, String> {
    stay.lines()
        .filter(|l| l.starts_with("S6\tpin\t"))
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c[2].to_owned(), c[3].to_owned())
        })
        .collect()
}

/// Every S6 pin has an `adopted` line and no line is `source=none`; returns the
/// lines of S6 pins as (pin name, class, source, `at` column).
fn s6_lines(rows: &[Vec<String>], stay: &str) -> BTreeSet<(String, String, String, String)> {
    let s6 = s6_pins(stay);
    assert!(!s6.is_empty(), "{stay}");
    assert!(!rows.iter().any(|r| r[3] == "source=none"), "{rows:?}");
    let mut out = BTreeSet::new();
    for (name, key) in &s6 {
        let mine: Vec<_> = rows.iter().filter(|r| &r[1] == key).collect();
        assert!(!mine.is_empty(), "S6 pin {name} has no adopted line: {rows:?}\n{stay}");
        for r in mine {
            let at = r[6].rsplit('/').next().unwrap().to_owned();
            out.insert((name.clone(), r[2].clone(), r[3].clone(), at));
        }
    }
    out
}

/// The class of each `adopted` line of an S6 pin, with the file of its site.
fn classes_at(lines: &BTreeSet<(String, String, String, String)>) -> BTreeSet<(&str, &str)> {
    lines.iter().map(|(_, class, _, at)| (class.as_str(), at.split('@').next().unwrap())).collect()
}

/// WP-266 review (F3), WP-250's unparsable-reader fixture: `dep/use.h` reads the
/// moving `remarks::moved_remark` through `main.cpp`'s directives, so the
/// publication gate rejects the reader and pins the mover. That pin has an
/// `adopted` line, `source=verify_gate`, of the gate's class and its own subject;
/// every S6 pin has a line and none is `source=none`.
#[test]
fn a_publication_gate_pin_has_a_verify_gate_line() {
    let ro = "#pragma once\nnamespace legacy {\ntemplate <class T> struct Expected { T value; };\n\
              namespace remarks {\nstruct P { int v; };\nExpected<P> make();\n}\n}\n";
    let main = "#include \"dep/ro.h\"\n#include \"api.h\"\nusing namespace legacy;\n\
                using namespace legacy::remarks;\n#include \"dep/use.h\"\n\
                Expected<P> remarks::make() { return Expected<P>{P{3}}; }\n\
                int main() { return (::legacy::remarks::make().value.v == 3 && use_it() == 4) ? 0 : 1; }\n";
    let files = [
        ("dep/ro.h", ro),
        ("dep/use.h", "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n"),
        (
            "api.h",
            "#pragma once\nnamespace legacy {\nnamespace remarks {\n\
             inline int moved_remark() { return 4; }\n}\n}\n",
        ),
        (
            "tools.h",
            "#pragma once\nnamespace legacy {\nnamespace tools {\ninline int tool() { return 2; }\n}\n}\n",
        ),
        ("main.cpp", main),
        (
            "other.cpp",
            "#include \"api.h\"\n#include \"tools.h\"\n\
             int z() { return legacy::tools::tool() + legacy::remarks::moved_remark(); }\n",
        ),
    ];
    let (summary, pins, stay) =
        adoption_run_with("gate", &files, &["main.cpp", "other.cpp"], &["--publish"]);
    let gate_pins: u64 = rounds_of(&summary)
        .iter()
        .filter_map(|r| get_field(r, "publication").and_then(|g| get_u64(g, "pins_added")))
        .sum();
    assert_eq!(gate_pins, 1, "{summary:?}");
    let rows = adopted(&pins);
    s6_lines(&rows, &stay);
    let key = &s6_pins(&stay)["legacy::remarks::moved_remark()"];
    let gate: Vec<_> = rows.iter().filter(|r| r[3] == "source=verify_gate").collect();
    assert_eq!(gate.len(), 1, "{rows:?}");
    let subject = format!("subject={key}");
    assert_eq!(
        gate[0][1..],
        [
            key.as_str(),
            "verify_rejected",
            "source=verify_gate",
            &subject,
            "name=",
            "at=",
            "sites=0"
        ],
        "{rows:?}"
    );
}

/// WP-266 review (F4), `old_leg_unproved`: `a.cpp`'s directive comes after a
/// read-only opening of `legacy`, yet the projection does not answer its old leg;
/// `t.h`'s directive in an unnamed namespace has no earlier staying opening and no
/// certified whole rename (`old_leg_unrenamed`). Both pair refusals pin `APInt`
/// and `operator==`, and each pin's lines name both rules at their directives.
#[test]
fn a_pair_whose_old_leg_is_unanswered_names_old_leg_unproved() {
    let files = [
        (
            "h.h",
            "#pragma once\nnamespace legacy { struct APInt { int v; };\n\
             inline bool operator==(unsigned long, const APInt&) { return true; } }\n",
        ),
        (
            "t.h",
            "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;\n\
             inline bool f(APInt a) { return 1ul == a; }\n}\n",
        ),
        ("dep/late.h", "#pragma once\nnamespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "#include \"t.h\"\n#include \"dep/late.h\"\nusing namespace legacy;\n\
             int user() { return f(APInt{1}) + stays(); }\n",
        ),
    ];
    let (_, pins, stay) = adoption_run("unproved", &files, &["a.cpp"]);
    let lines = s6_lines(&adopted(&pins), &stay);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(
        classes_at(&lines),
        BTreeSet::from([
            ("directive_visibility_unknown:old_leg_unproved", "a.cpp"),
            ("directive_visibility_unknown:old_leg_unrenamed", "t.h"),
        ]),
        "{lines:?}"
    );
}

/// WP-266 review (F4), `fallback_unseen`: WP-351's contested header target. Both
/// directives of `uses.h` join the fallback set in round one; in `b.cpp`'s image
/// `sys`'s nominee has no stayers' opening, so the fallen `using namespace sys;`
/// refuses and pins its pair's subject `moving_sys`.
#[test]
fn a_fallen_pair_whose_nominee_the_image_lacks_names_fallback_unseen() {
    let dep = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
               namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
    let files = [
        ("dep/keep.h", dep),
        (
            "own.h",
            "#pragma once\nnamespace legacy {\nint owned_fn();\nnamespace sys { int moving_sys(); }\n}\n",
        ),
        ("uses.h", "#pragma once\nusing namespace legacy;\nusing namespace sys;\n"),
        (
            "a.cpp",
            "#include \"dep/keep.h\"\n#include \"own.h\"\n#include \"uses.h\"\n\
             namespace legacy { int owned_fn() { return 1; } \
             namespace sys { int moving_sys() { return 2; } } }\n\
             int user() { return owned_fn() + stays_sys() + moving_sys(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"uses.h\"\nint user2() { return moving_sys(); }\n",
        ),
    ];
    let (_, pins, stay) = adoption_run("fallback-unseen", &files, &["a.cpp", "b.cpp"]);
    let lines = s6_lines(&adopted(&pins), &stay);
    assert_eq!(
        lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        ["legacy::sys::moving_sys()"],
        "{lines:?}"
    );
    assert_eq!(
        classes_at(&lines),
        BTreeSet::from([("directive_visibility_unknown:fallback_unseen", "uses.h")]),
        "{lines:?}"
    );
}

/// WP-266 review (F4), `moved_target`: a W1 wrap carries `using namespace sys;`
/// into `acme`, where its relative target would name nothing, and the plan does
/// not write it: the root's rename is refused at the directive and pins the mover.
#[test]
fn a_moved_directive_with_an_unwritten_target_names_moved_target() {
    let header = "namespace legacy {\nnamespace sys { int member(); }\n\
                  namespace detail { struct Unit { static const char value; }; }\n}\n\
                  namespace imported = ::legacy::sys;\n";
    let source = "#include \"dep/keep.h\"\nnamespace legacy {\nusing namespace sys;\n\
                  const char legacy::detail::Unit::value = 'z';\nint moving() { return 1; }\n}\n\
                  namespace legacy { int elsewhere() { return 2; } }\n";
    let (_, pins, stay) =
        adoption_run("moved-target", &[("dep/keep.h", header), ("a.cpp", source)], &["a.cpp"]);
    let lines = s6_lines(&adopted(&pins), &stay);
    assert_eq!(
        lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        ["legacy::moving()"],
        "{lines:?}"
    );
    assert_eq!(
        classes_at(&lines),
        BTreeSet::from([("directive_visibility_unknown:moved_target", "a.cpp")]),
        "{lines:?}"
    );
}
