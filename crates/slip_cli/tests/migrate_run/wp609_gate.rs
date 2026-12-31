//! What the publication gate says of each reader (WP-609, `spec/migrate.md`
//! §8): beside the pair of rows of a kept using-directive, and in the summary
//! of a reader that is not verified. At C++17, C++20 and C++23, with the site
//! ladders, and with the judged engine where a test says so.

use slip_model::{Shard, Status};

use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, migrate_at};
use super::wp584_operators::write_image;
use super::wp636_stays::{causes, gccs, refused_an_image, same_value};
use super::*;

#[path = "definitions_without_a_row.rs"]
mod definitions_without_a_row;
#[path = "reflected_template_argument.rs"]
mod reflected_template_argument;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// For [`migrate`] and those like it.
const BY_LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "20"];
const JUDGED: (&str, &[&str]) = ("judged", &["--judged-control"]);
/// For [`migrate_at`], which sets the number of rounds itself.
const ALL_MODES: [(&str, &[&str]); 2] = [("ladders", LADDERS), JUDGED];

struct End {
    /// The exit value before the move and after; `None` when nothing moves.
    exits: (i32, Option<i32>),
    /// The gate's record of the last round.
    gate: Value,
    /// The findings of each reader that a gate rejected, in every round.
    rejected: Vec<Counts>,
    /// The causes of their indeterminate findings, in the same order.
    causes: Vec<Counts>,
    /// What the engine left in place.
    stays: Stays,
    /// Why each reader that the run gave up was given up.
    frozen: Vec<String>,
    /// How many names were pinned by each class.
    pinned: Counts,
    /// Whether a reader that verify does not accept stopped the run.
    held: bool,
    out: String,
    patch: String,
}

fn exit(root: &Path, standard: &str, image: Option<&Path>) -> i32 {
    let executable = root.join(if image.is_some() { "after" } else { "before" });
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={standard}")).arg("-w").arg(root.join("src/m.cpp"));
    if let Some(vfs) = image {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    let output = clang.arg("-o").arg(&executable).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    proc::program(&executable).status().unwrap().code().expect("the program crashed")
}

/// Migrates `m.cpp`, which can include the read-only `dep/d.h`.
fn migrate(tag: &str, standard: &str, options: &[&str], dep: &str, main: &str) -> End {
    migrate_by_policy(tag, standard, options, "", dep, main)
}

fn migrate_by_policy(
    tag: &str,
    standard: &str,
    options: &[&str],
    policy: &str,
    dep: &str,
    main: &str,
) -> End {
    let run = |root: &Path, image: Option<&Path>| exit(root, standard, image);
    migrate_and(tag, standard, options, policy, dep, main, run)
}

/// `exit` runs the program, as it was or as the image of `vfs.json` has it.
fn migrate_and(
    tag: &str,
    standard: &str,
    options: &[&str],
    policy: &str,
    dep: &str,
    main: &str,
    exit: impl Fn(&Path, Option<&Path>) -> i32,
) -> End {
    let root = test_root(&format!("wp609-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/d.h"), dep).unwrap();
    fs::write(src.join("m.cpp"), main).unwrap();
    fs::write(root.join("policy"), policy).unwrap();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["m.cpp"], standard);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(one_pass(options));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--store", root.join("store")),
        ("--policy", root.join("policy")),
        ("--patch", root.join("patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let patch = fs::read_to_string(root.join("patch")).unwrap_or_default();
    let after = (!patch.trim().is_empty()).then(|| exit(&root, Some(&root.join("vfs.json"))));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let rounds = summary.get("rounds").unwrap().as_array().unwrap();
    let gate = rounds.iter().rev().find_map(|r| r.get("publication")).expect("a gate").clone();
    let rejected = (rounds.iter().filter_map(|r| r.get("publication")))
        .flat_map(|gate| gate.get("rejected").unwrap().as_array().unwrap())
        .map(|row| (members(row, "findings"), members(row, "causes")));
    let (rejected, causes) = rejected.unzip();
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    let frozen = frozen.iter().map(|row| get_str(row, "cause").unwrap().to_owned()).collect();
    let pinned = members(summary.get("stayer_census").unwrap(), "pinned_by_class");
    let held = get_str(&summary, "stop_reason") == Some("reader_not_accepted");
    let exits = (exit(&root, None), after);
    let stays = stays(rounds);
    End { exits, gate, rejected, causes, stays, frozen, pinned, held, out, patch }
}

impl End {
    /// The gate rejects no reader. The run still publishes nothing, because
    /// verify does not accept one (WP-477).
    fn is_held(&self, at: &str) {
        assert!(self.held, "{at}");
        assert_eq!((self.exits.1, self.patch.as_str()), (None, ""), "{at}");
        assert!(self.frozen.is_empty() && self.rejected.is_empty(), "{at}: {:?}", self.frozen);
        assert_eq!(get_u64(&self.gate, "unverified"), Some(1), "{at}");
        let named = self.gate.get("published_not_verified").unwrap().as_array().unwrap();
        assert!(named.is_empty() && !self.out.contains("published, not verified"), "{at}");
    }
}

impl End {
    /// See [`limit`].
    fn tells(&self, overruled: Option<&str>) {
        let line = "records overruled by an equal outcome digest: ";
        let line = self.out.lines().find_map(|l| l.strip_prefix(line));
        let Some(row) = overruled else {
            assert_eq!(line, None, "{}", self.out);
            let undecided = "1 reader(s): 1 decided by the records, 1 of them although a row \
                stayed undecided; 0 accepted by the compiled comparison; 0 refused";
            assert!(self.out.lines().any(|l| l == undecided), "{}", self.out);
            assert!(self.out.contains("; undecided 1 equal, "), "{}", self.out);
            return;
        };
        let told = format!("/src/m.cpp: 1 row(s): {row}");
        assert!(line.is_some_and(|line| line.ends_with(&told)), "{row}: {}", self.out);
    }
}

type Counts = Vec<(String, u64)>;

/// What the engine leaves in the old namespace because a reader refuses the
/// image (`judged_control.stays`), and the evidence of the refusals.
struct Stays {
    /// The names of the units, sorted.
    units: Vec<String>,
    /// The kind of a finding and what each image has there, or a diagnostic.
    evidence: Vec<String>,
}

impl Stays {
    fn has(&self, kind: &str) -> bool {
        self.evidence.iter().any(|row| row.starts_with(kind))
    }
}

fn stays(rounds: &[Value]) -> Stays {
    let array = |value: &Value, key: &str| value.get(key).unwrap().as_array().unwrap().to_vec();
    let kept = (rounds.iter().filter_map(|round| round.get("site_ladders")))
        .filter_map(|ladders| ladders.get("judged_control"))
        .flat_map(|control| array(control, "stays"));
    let (mut units, mut evidence) = (Vec::new(), Vec::new());
    for stay in kept {
        let named = array(&stay, "units");
        units.extend(named.iter().map(|unit| get_str(unit, "name").unwrap().to_owned()));
        for reader in array(stay.get("unpublished").unwrap(), "readers") {
            for row in array(&reader, "rows") {
                let found = row.get("evidence").unwrap();
                if let Some(kind) = get_str(found, "kind") {
                    let what = |image| get_str(found.get(image)?, "what");
                    evidence.push(format!("{kind} {:?} {:?}", what("pre"), what("post")));
                } else if let Some(message) = get_str(found, "message") {
                    evidence.push(format!("diagnostic {message}"));
                }
            }
        }
    }
    units.sort();
    Stays { units, evidence }
}

fn members(row: &Value, key: &str) -> Counts {
    let Some(Value::Object(counts)) = row.get(key) else { panic!("{key}: {row:?}") };
    let count = |(name, n): &(String, Value)| match n {
        Value::Int(n) => (name.clone(), u64::try_from(*n).unwrap()),
        _ => panic!("{name}: {n:?}"),
    };
    counts.iter().map(count).collect()
}

fn counts(rows: &[(&str, u64)]) -> Counts {
    rows.iter().map(|&(name, n)| (name.to_owned(), n)).collect()
}

/// The read-only part of `legacy`. `sub::Big` stays, and its conversion
/// function is defined in `m.cpp`.
const STAYS: &str = "#pragma once\n\
    namespace legacy { inline int stays() { return 0; } namespace sub { struct Delta { int v; };\n\
    struct Big { int v; operator Delta() const; }; inline int x() { return 3; } } }\n";
/// After the move the dependent call `w(t, 0)` chooses this one, 50 for 7.
const TAKES_OVER: &str =
    "namespace acme { template <class T, class = void> constexpr int w(T, int) { return 50; } }\n";
/// `using namespace legacy;` is kept for the name of the conversion function,
/// so the image has no directive for the part that moves. Verify then has the
/// pair of rows `removed <using_directive legacy>` and `added
/// <using_directive legacy (the part the rule leaves)>`.
const SPLIT: &str = "#include \"dep/d.h\"\n\
    namespace legacy { struct S {}; inline int moves() { return 1; }\n\
    template <class T> constexpr int w(T, long) { return 7; }\n\
    template <class T> int h(T t) { return w(t, 0); } }\n\
    using namespace legacy;\n\
    namespace legacy { namespace sub { inline int y() { return 3; } } }\n\
    sub::Big::operator sub::Delta() const { return Delta{v}; }\n\
    int go() { return moves() + sub::x() + sub::y(); }\n";
const CALL: &str = "int main() { return go() - 7 + ::legacy::h(::legacy::S()); }\n";
/// The type of `a` has no complete digest: the function is `indeterminate`.
const ARRAY: &str = "int k(int n) { int a[n]; a[0] = 0; return a[0]; }\n\
    int main() { return go() + k(1); }\n";

/// The pair alone does not reject. Verify accepts the reader by outcome; the
/// using-directive is kept and nothing in the reader looks a moved
/// declaration up through it.
#[test]
fn a_reader_with_the_pair_of_a_kept_directive_is_published() {
    for standard in STANDARDS {
        let end = migrate("pair", standard, BY_LADDERS, STAYS, &format!("{SPLIT}{CALL}"));
        assert!(end.patch.contains("\n using namespace legacy;\n"), "{}", end.patch);
        assert_eq!(end.exits, (7, Some(7)), "{standard}");
        assert_eq!(get_u64(&end.gate, "unverified"), Some(0), "{:?}", end.gate);
        assert!(!end.out.contains("not verified"), "{}", end.out);
    }
}

/// With a changed row beside the pair the reader is rejected: verify does not
/// accept it by outcome, and the changed row is not the pair's.
#[test]
fn a_changed_row_beside_the_pair_rejects() {
    for standard in STANDARDS {
        let dep = format!("{STAYS}{TAKES_OVER}");
        let main = format!("{SPLIT}{CALL}");
        let end = migrate("changed", standard, BY_LADDERS, &dep, &main);
        assert_eq!(end.exits, (7, None), "{standard}: {}", end.patch);
    }
}

/// The gate lets a reader pass that is not accepted, and whose only rows that
/// say something changed are the pair: Kiln clears the pair
/// (`verify.findings.nominations_clear`, WP-255). Verify stops the run.
#[test]
fn a_reader_not_accepted_whose_pair_is_cleared_is_held() {
    for standard in STANDARDS {
        let main = format!("{SPLIT}{ARRAY}");
        let end = migrate("cleared", standard, BY_LADDERS, STAYS, &main);
        assert_eq!(get_u64(&end.gate, "nomination_only"), Some(1), "{:?}", end.gate);
        assert_eq!(end.exits, (7, None), "{standard}");
        end.is_held(&format!("{standard}: {}", end.out));
    }
}

/// The summary and the last lines name a reader as published only when its image
/// is, and site ladders publish none that verify does not accept. With a policy
/// that keeps everything they check an image without an edit.
#[test]
fn a_reader_whose_image_is_not_published_is_not_named() {
    let main = "namespace legacy { inline int s() { return 7; } }\n\
        int k(int n) { int a[n]; a[0] = 0; return a[0]; }\n\
        int main() { return legacy::s() + k(1); }\n";
    for standard in STANDARDS {
        for (tag, policy) in [("named-moves", ""), ("named-stays", "stay legacy::s\n")] {
            let end = migrate_by_policy(tag, standard, BY_LADDERS, policy, "", main);
            let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
            assert_eq!(end.exits, (7, None), "{at}");
            let rows = end.gate.get("published_not_verified").unwrap().as_array().unwrap();
            assert!(rows.is_empty(), "{at}");
            assert!(!end.out.contains("published, not verified:"), "{at}");
            // The count beside the rows is of every reader, as before.
            assert_eq!(get_u64(&end.gate, "unverified"), Some(1), "{at}");
        }
    }
}

/// A read-only `Dep` outside every namespace, and one in the destination that
/// a function finds after the move, 50 for 7.
const DEP: &str = "struct Dep { int k() const { return 7; } };\n";
const DEP_OF_ACME: &str = "namespace acme { struct Dep { int k() const { return 50; } }; }\n";
/// Functions that hold one part the digest does not record, beside the call
/// that changes: the function and the call.
const NOT_RECORDED: [(&str, &str, &str); 2] = [
    ("array", "int h(int n) { int a[n]; a[0] = 0; return Dep().k() + a[0]; }", "h(3)"),
    (
        "befriended-class",
        "int h() { struct L { friend struct Nowhere; }; struct Nowhere *p = nullptr;\n\
         return Dep().k() + (p != nullptr); }",
        "h()",
    ),
];

/// The exit value with a GNU compiler, `None` where it is not installed.
fn gnu_exit(compiler: &str, root: &Path, options: &[&str], dep: &str, main: &str) -> Option<i32> {
    if !proc::tool(compiler).arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("no {compiler}: its half is SKIPPED");
        return None;
    }
    let src = root.join("gnu");
    fs::create_dir_all(src.join("dep")).unwrap();
    fs::write(src.join("dep/d.h"), dep).unwrap();
    fs::write(src.join("m.cpp"), main).unwrap();
    let executable = root.join("gnu-program");
    let mut gcc = proc::tool(compiler);
    gcc.args(options).arg("-w").arg(src.join("m.cpp"));
    let output = gcc.arg("-o").arg(&executable).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Some(proc::program(&executable).status().unwrap().code().expect("the program crashed"))
}

/// One part of a function that is recorded in neither image does not hide the
/// rest of it.
/// Without the changed call the gate lets the same function pass, and it is held.
/// The image with the changed call returns 50 for 7.
#[test]
fn a_part_that_is_not_recorded_hides_no_change_beside_it() {
    for standard in STANDARDS {
        for (name, function, call) in NOT_RECORDED {
            let main = format!(
                "#include \"dep/d.h\"\nnamespace legacy {{ {function} }}\n\
                 int main() {{ return legacy::{call}; }}\n"
            );
            let moved = main.replace("legacy", "acme");
            let root = test_root(&format!("wp609-by-hand-{name}-{standard}"));
            for (dep, value) in [(format!("{DEP_OF_ACME}{DEP}"), 50), (DEP.to_owned(), 7)] {
                for (main, value) in [(&main, 7), (&moved, value)] {
                    let std = format!("-std={standard}");
                    let exit = gnu_exit("g++-14", &root, &[&std], &dep, main);
                    assert!([None, Some(value)].contains(&exit), "{main}: {exit:?}");
                }
                let tag = format!("beside-{name}-{value}");
                let end = migrate(&tag, standard, BY_LADDERS, &dep, &main);
                let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
                assert_eq!(end.exits, (7, None), "{at}");
                if value == 7 {
                    end.is_held(&at);
                } else {
                    // The judge refutes what `Dep` names, and `h` stays.
                    assert_eq!(end.pinned, counts(&[("judge", 1)]), "{at}");
                }
            }
        }
    }
}

/// A class that only `struct Nowhere *` in a block declares is recorded
/// (WP-652), so the function that names it has no gap. The function that changes
/// has a `changed` row, and neither mode publishes it so. The engine then writes
/// `::Dep` (WP-964), which is right; a name in the argument of a macro has no such
/// offer, and nothing is published. Without the change both modes publish it,
/// verified.
///
/// In the last program the image finds a `Nowhere` of the destination. Until
/// WP-652 the function was indeterminate in the source only.
#[test]
fn a_class_that_a_block_declares_hides_no_change_beside_it() {
    let _back_out = back_out::back_out();
    let programs = [
        ("same", DEP.to_owned(), "Dep", [Some(7); 2]),
        ("changed", format!("{DEP_OF_ACME}{DEP}"), "Dep", [None, Some(7)]),
        ("changed-macro", format!("{NAME}{DEP_OF_ACME}{DEP}"), "NAME(Dep)", [None; 2]),
        (
            "one-image",
            format!("{NAME}namespace acme {{ struct Nowhere; }}\n{DEP_OF_ACME}{DEP}"),
            "NAME(Dep)",
            [None; 2],
        ),
    ];
    let with_dep = "#include \"dep/d.h\"\nnamespace legacy {\n\
        int h() { struct Nowhere *p = nullptr; return Dep().k() + (p != nullptr); }\n}\n\
        int main() { return legacy::h(); }\n";
    for standard in STANDARDS {
        for (name, dep, written, [after, engine]) in &programs {
            let root = test_root(&format!("wp609-block-class-by-hand-{name}-{standard}"));
            let main = &with_dep.replace("Dep()", &format!("{written}()"));
            let moved = main.replace("legacy", "acme");
            for (main, value) in [(main, 7), (&moved, after.unwrap_or(50))] {
                let exit = gnu_exit("g++-14", &root, &[&format!("-std={standard}")], dep, main);
                assert!([None, Some(value)].contains(&exit), "{main}: {exit:?}");
            }
            for (mode, options) in [("ladders", BY_LADDERS), JUDGED] {
                let tag = format!("block-class-{name}-{mode}");
                let end = migrate(&tag, standard, options, dep, main);
                let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
                let after = if mode == JUDGED.0 { engine } else { after };
                assert_eq!(end.exits, (7, *after), "{at}");
                if after.is_some() {
                    assert_eq!(get_u64(&end.gate, "unverified"), Some(0), "{at}");
                } else {
                    // The judge refutes what `Dep` names, and `h` stays.
                    let cause = if mode == JUDGED.0 { "hold:finding" } else { "judge" };
                    assert_eq!(end.pinned, counts(&[(cause, 1)]), "{at}");
                }
            }
        }
    }
}

/// Functions that change, where the gate has no recorded part to compare: the
/// gap is in one image only (WP-667), or the changed name is inside the gap
/// (WP-644).
const HIDDEN: [(&str, &str, &str); 2] = [
    (
        "one-image",
        "namespace acme { constexpr int N = 1; struct Dep { int k() const { return 50; } }; }\n\
         static int N = 1;\n\
         struct Dep { int k() const { return 7; } };\n",
        "int h() { int a[N]; a[0] = 0; return Dep().k() + a[0]; }",
    ),
    (
        "inside",
        "namespace acme { struct Dep { char c[9]; }; }\n\
         struct Dep { char c; };\n",
        "int h() { int n = 1; Dep (*a)[n] = 0; return sizeof *a == 1 ? 7 : 50; }",
    ),
];

/// The gate does not see the change (`spec/migrate.md` §8), and the image
/// returns 50 for 7. Site ladders publish nothing.
#[test]
fn a_gap_in_one_image_or_around_the_changed_name_is_not_published() {
    for standard in STANDARDS {
        for (name, dep, function) in HIDDEN {
            let main = format!(
                "#include \"dep/d.h\"\nnamespace legacy {{ {function} }}\n\
                 int main() {{ return legacy::h(); }}\n"
            );
            let root = test_root(&format!("wp609-hidden-{name}-{standard}"));
            for (main, value) in [(&main, 7), (&main.replace("legacy", "acme"), 50)] {
                let exit = gnu_exit("g++-14", &root, &[&format!("-std={standard}")], dep, main);
                assert!([None, Some(value)].contains(&exit), "{main}: {exit:?}");
            }
            let end = migrate(&format!("hidden-{name}"), standard, BY_LADDERS, dep, &main);
            let at = format!("{name} {standard}: {}\n{}", end.out, end.patch);
            assert_eq!(end.exits, (7, None), "{at}");
            assert_eq!(end.frozen, ["verify_rejected"], "{at}");
        }
    }
}

/// The one name of `<meta>` that the programs need, without the header.
const INFO: &str = "#include \"dep/d.h\"\n\
    namespace std { namespace meta { using info = decltype(^^int); } }\n";
/// Nothing offers another spelling for a name in the argument of this macro.
const NAME: &str = "#define NAME(X) X\n";
/// Programs in which a reflection is only a template argument, and which ask
/// what specialisation it makes: by its static, or by its address. The
/// destination has an entity of the same name.
const REFLECTED: [(&str, &str, &str); 2] = [
    (
        "static",
        "void on_open();",
        "template <std::meta::info E> int hits = 0;\n\
         inline int read_open() { return hits<^^on_open> == 1 ? 7 : 50; }\n\
         namespace legacy { int h() { hits<^^NAME(on_open)>++; return ::read_open(); } }\n",
    ),
    (
        "address",
        "struct Dep {};",
        "template <std::meta::info E> int id = 0;\n\
         int *outer() { return &id<^^Dep>; }\n\
         namespace legacy { int h() { return &id<^^NAME(Dep)> == ::outer() ? 7 : 50; } }\n",
    ),
];

/// The digest of a template argument says what is reflected (WP-772), so the
/// function that moves has a `changed` row, and neither mode publishes the
/// image, which returns 50 for 7 with GCC 16. No row is undecided. The engine
/// leaves the function in place, and then nothing moves. The ladders plan the
/// stay themselves, so their gate has no reader to reject. The name is in the
/// argument of a macro: a plain one has its path (WP-964), and that image is
/// right.
#[test]
fn a_reflection_says_which_specialisation_a_program_uses() {
    const NOT_RUN: i32 = -1;
    let _back_out = back_out::back_out();
    for (name, declared, program) in REFLECTED {
        let dep = format!("{NAME}namespace acme {{ {declared} }}\n{declared}\n");
        let main = format!("{INFO}{program}int main() {{ return legacy::h(); }}\n");
        let moved = main.replace("legacy", "acme");
        let root = test_root(&format!("wp609-reflected-{name}"));
        let options = ["-std=c++26", "-freflection"];
        for (text, value) in [(&main, 7), (&moved, 50)] {
            let exit = gnu_exit("g++-16", &root, &options, &dep, text);
            assert!([None, Some(value)].contains(&exit), "{text}: {exit:?}");
        }
        for (mode, options) in [JUDGED, ("ladders", BY_LADDERS)] {
            let tag = format!("reflected-{name}-{mode}");
            let end = migrate_and(&tag, "c++26", options, "", &dep, &main, |_, _| NOT_RUN);
            let at = format!("{tag}: {}\n{}", end.out, end.patch);
            assert_eq!((end.exits.1, end.patch.as_str()), (None, ""), "{at}");
            let changed = |rows: &Counts| rows.iter().any(|(kind, _)| kind == "changed");
            assert!(!end.rejected.iter().any(changed), "{at}: {:?}", end.rejected);
            let stays: &[&str] = if mode == "judged" { &["legacy::h()"] } else { &[] };
            assert_eq!(end.stays.units, stays, "{at}");
            assert_eq!(end.stays.has("Changed "), mode == "judged", "{at}");
            assert!(!end.stays.has("Indeterminate "), "{at}: {:?}", end.stays.evidence);
            assert!(end.causes.iter().all(Vec::is_empty), "{at}: {:?}", end.causes);
        }
    }
}

/// After the move the call `f(t, 0)` has one more candidate and chooses the
/// same function. The type of that candidate instantiates `g`, so only the
/// image after the move has what `@USE@` names: a definition that a program
/// can reach by its assembler label or by a declaration outside the class.
const CANDIDATE: &str = "@ENTITY@\n\
    namespace acme { template <class T> inline auto g() { @USE@; return 0; }\n\
    template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; } }\n";
const CHOSEN: &str = "#include \"dep/d.h\"\n\
    namespace legacy { struct S {}; inline int f(S, int) { return 7; }\n\
    template <class T> int h(T t) { return f(t, 0); } }\n";
/// Each entity: its name, itself, how `g` names it, and a `main` that
/// returns 50 when the image has it.
const ENTITIES: [(&str, &str, &str, &str); 5] = [
    (
        "label-function",
        "extern \"C\" __attribute__((weak)) int hook();\n\
         template <class T> struct Reg { static int r() __asm__(\"hook\") { return 50; } };",
        "(void)&Reg<T>::r",
        "return hook ? hook() : 7;",
    ),
    (
        "label-variable",
        "extern \"C\" __attribute__((weak)) int hook;\n\
         template <class T> struct Reg { static int r __asm__(\"hook\"); };\n\
         template <class T> int Reg<T>::r = 50;",
        "(void)&Reg<T>::r",
        "return &hook ? hook : 7;",
    ),
    (
        "friend",
        "__attribute__((weak)) int hook(int);\n\
         template <class T> struct Set { friend int hook(int) { return 50; } };",
        "(void)sizeof(Set<T>)",
        "return hook ? hook(0) : 7;",
    ),
    (
        "friend-template",
        "template <class U> __attribute__((weak)) int hook(U);\n\
         template <class T> struct Set { template <class U> friend int hook(U) { return 50; } };",
        "(void)sizeof(Set<T>)",
        "int (*volatile p)(int) = &hook<int>; return p ? p(0) : 7;",
    ),
    // The front end joins the two (Kiln WP-5751).
    (
        "block-scope",
        "template <class T> struct Set { friend int hook(int) { return 50; } };",
        "(void)sizeof(Set<T>)",
        "extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7;",
    ),
];

/// The dependency and `m.cpp`.
fn chosen(entity: &str, user: &str, body: &str) -> [String; 2] {
    let dep = CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", user);
    [dep, format!("{CHOSEN}int main() {{ int x = legacy::h(legacy::S()); {body} }}\n")]
}

/// The old loop refuses the image too, for `row` alone among the rows that say
/// that something changed.
fn one_image_in_the_old_loop(tag: &str, entity: &str, user: &str, body: &str, row: &str) {
    let [dep, main] = chosen(entity, user, body);
    for standard in STANDARDS {
        let end = migrate(&format!("{tag}-ordinary"), standard, &[ORDINARY], &dep, &main);
        assert_eq!(end.exits, (7, None), "{tag} {standard}: {}", end.patch);
        assert_eq!(end.frozen, ["verify_rejected"], "{tag} {standard}");
        let [rows] = &end.rejected[..] else { panic!("{tag}: {:?}", end.rejected) };
        let mut definite = rows.clone();
        definite.retain(|(kind, _)| !kind.ends_with("indeterminate"));
        assert_eq!(definite, counts(&[(row, 1)]), "{tag} {standard}: {rows:?}");
    }
}

/// One pass over a closed world publishes the image, which returns the second
/// of `exits` for the first. It prints the row of the records that an equal
/// digest overrules, or, where `overruled` is `None`, that a row stayed
/// undecided, which an equal digest decides.
fn limit(tag: &str, [dep, main]: &[String; 2], exits: (i32, i32), overruled: Option<&str>) {
    for standard in STANDARDS {
        let end = migrate(&format!("{tag}-one-pass"), standard, &ONE_PASS, dep, main);
        assert_eq!(end.exits, (exits.0, Some(exits.1)), "{tag} {standard}: {}", end.out);
        end.tells(overruled);
    }
}

fn one_image(tag: &str, entity: &str, user: &str, body: &str) {
    let [dep, main] = chosen(entity, user, body);
    for standard in STANDARDS {
        let end = migrate(tag, standard, BY_LADDERS, &dep, &main);
        assert_eq!(end.exits, (7, None), "{tag} {standard}: {}", end.patch);
        assert_eq!(end.frozen, ["verify_rejected"], "{tag} {standard}");
    }
}

/// Published before WP-609, 50 for 7. The one pass publishes the images of the
/// two labels, which the old loop refuses (WP-1018).
#[test]
fn a_definition_of_one_image_that_the_program_finds_is_refused() {
    for (name, entity, user, body) in ENTITIES {
        let tag = format!("found-{name}");
        one_image(&tag, entity, user, body);
        if name.starts_with("label-") {
            one_image_in_the_old_loop(&tag, entity, user, body, "derived_only_post");
        }
    }
}

/// Where `@VLA@` is, a function holds an array of variable length, whose type
/// is not recorded: the definition of one image is then indeterminate. The
/// last one is a friend that only a block-scope declaration names.
const NOT_RECORDED_ENTITIES: [(&str, &str, &str, &str); 6] = [
    (
        "constructor",
        "inline int count = 7;\n\
         template <class T> struct Reg {\n\
         __attribute__((constructor)) static void r() { @VLA@ count = 50 + a[0]; } };",
        "(void)&Reg<T>::r",
        "return count;",
    ),
    (
        "initializer",
        "inline int count = 7;\n\
         template <class T> struct Reg { static int r; };\n\
         template <class T> int Reg<T>::r = [] { @VLA@ count = 50 + a[0]; return 1; }();",
        "(void)&Reg<T>::r",
        "return count;",
    ),
    (
        "local-constructor",
        "inline int count = 7;",
        "struct L { __attribute__((constructor)) static void r() { @VLA@ count = 50 + a[0]; } };\n\
         (void)&L::r",
        "return count;",
    ),
    (
        "label",
        "extern \"C\" __attribute__((weak)) int hook();\n\
         template <class T> struct Reg {\n\
         static int r() __asm__(\"hook\") { @VLA@ return 50 + a[0]; } };",
        "(void)&Reg<T>::r",
        "return hook ? hook() : 7;",
    ),
    (
        "friend",
        "__attribute__((weak)) int hook(int);\n\
         template <class T> struct Set { friend int hook(int) { @VLA@ return 50 + a[0]; } };",
        "(void)sizeof(Set<T>)",
        "return hook ? hook(0) : 7;",
    ),
    (
        "block-scope",
        "template <class T> struct Set { friend int hook(int) { @VLA@ return 50 + a[0]; } };",
        "(void)sizeof(Set<T>)",
        "extern int hook(int) __attribute__((weak)); return hook ? hook(0) : 7;",
    ),
];
const VLA: &str = "int n = 3; int a[n]; a[0] = 0;";

/// The definition of one image is not recorded completely, which is no reason to
/// publish it, 50 for 7. The one pass publishes the image of the label, which
/// the old loop refuses (WP-1018).
#[test]
fn a_definition_of_one_image_that_is_not_recorded_is_refused() {
    for (name, entity, user, body) in NOT_RECORDED_ENTITIES {
        let [entity, user] = [entity, user].map(|text| text.replace("@VLA@", VLA));
        let tag = format!("unrecorded-{name}");
        one_image(&tag, &entity, &user, body);
        if name == "label" {
            one_image_in_the_old_loop(&tag, &entity, &user, body, "recorded_part_differs");
        }
    }
}

const STAYING_CALL: &str = "#include \"dep/d.h\"\n\
    namespace legacy { struct S {}; inline int f(S, int) { return 7; } }\n\
    template <class T> int h(T t) { return f(t, 0); }\n";

/// The dependency and `m.cpp`, where `name` is defined before the move alone.
fn going(name: &str) -> [String; 2] {
    let (entity, user, body) = if name == "local-label" {
        (LOCAL_LABEL, LOCAL_LABELS[0].1, HOOK)
    } else {
        let of = NOT_RECORDED_ENTITIES.iter().find(|e| e.0 == name).unwrap();
        (of.1, of.2, of.3)
    };
    let dep = CANDIDATE.replace("namespace acme", "namespace legacy");
    let dep = dep.replace("@ENTITY@", entity).replace("@USE@", user).replace("@VLA@", VLA);
    [dep, format!("{STAYING_CALL}int main() {{ int x = h(legacy::S()); {body} }}\n")]
}

/// The definition that only the image before the move has, 7 for 50: the
/// template stays, and the call that moves finds it no more. The one pass
/// publishes the images of the two labels, which the old loop refuses (WP-1018).
#[test]
fn a_definition_that_goes_and_is_not_recorded_is_refused() {
    for name in ["constructor", "label", "local-label"] {
        let [dep, main] = going(name);
        for standard in STANDARDS {
            let end = migrate(&format!("goes-{name}"), standard, BY_LADDERS, &dep, &main);
            assert_eq!(end.exits, (50, None), "{name} {standard}: {}", end.patch);
            if name != "constructor" {
                let tag = format!("goes-{name}-ordinary");
                let end = migrate(&tag, standard, &[ORDINARY], &dep, &main);
                assert_eq!(end.exits, (50, None), "{tag} {standard}: {}", end.patch);
            }
        }
    }
}

/// The same array where nothing can miss the definition: the gate lets it pass,
/// and verify stops the run.
#[test]
fn an_unrecorded_definition_of_one_image_that_nothing_can_miss_is_held() {
    let entity = "template <class T> struct Reg { static int r() { @VLA@ return 50 + a[0]; } };";
    let dep = CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", "(void)&Reg<T>::r");
    let dep = dep.replace("@VLA@", VLA);
    let main = format!("{CHOSEN}int main() {{ return legacy::h(legacy::S()); }}\n");
    for standard in STANDARDS {
        let end = migrate("unmissed", standard, BY_LADDERS, &dep, &main);
        end.is_held(&format!("{standard}: {}", end.out));
    }
}

/// A stated limit of the one pass (WP-1018): an equal outcome digest overrules
/// the records, and it does not cover a definition with an assembler label that
/// only one image has. The images are published and are wrong with Clang, 50 for
/// 7 or 7 for 50. The test turns when the digest covers such a definition.
#[test]
fn limit_label_only_one_image_has_overrules_the_records() {
    for (name, row) in [
        ("label-function", "DerivedOnlyPost Reg<acme::S>::r()::<definition>"),
        ("label-variable", "DerivedOnlyPost Reg<acme::S>::r::<definition>"),
    ] {
        let (_, entity, user, body) = ENTITIES.iter().find(|e| e.0 == name).unwrap();
        limit(&format!("found-{name}"), &chosen(entity, user, body), (7, 50), Some(row));
    }
    for (name, user) in LOCAL_LABELS {
        let row = "DerivedOnlyPost acme::g<acme::S>()::<definition>";
        let program = chosen(LOCAL_LABEL, user, HOOK);
        limit(&format!("local-{name}"), &program, (7, 50), Some(row));
    }
    let row = "DerivedOnlyPre legacy::g<legacy::S>()::<definition>";
    limit("goes-local-label", &going("local-label"), (50, 7), Some(row));
}

/// The same stated limit where the definition has an array, so that the records
/// leave its row undecided: the equal digest then decides, and no row is named
/// as overruled. The test turns when the digest covers a definition with an
/// assembler label that only one image has.
#[test]
fn limit_label_only_one_image_has_decides_an_undecided_row() {
    let (_, entity, user, body) = NOT_RECORDED_ENTITIES.iter().find(|e| e.0 == "label").unwrap();
    let program = chosen(&entity.replace("@VLA@", VLA), user, body);
    limit("unrecorded-label", &program, (7, 50), None);
    limit("goes-label", &going("label"), (50, 7), None);
}

/// `int hook()` as `main` asks for it.
const HOOK: &str = "return hook ? hook() : 7;";
const LOCAL_LABEL: &str = "extern \"C\" __attribute__((weak)) int hook();";
/// A member function with an assembler label, in a class local to a function
/// template: what `g` declares.
const LOCAL_LABELS: [(&str, &str); 4] = [
    ("member", "struct L { static int r() __asm__(\"hook\") { return 50; } }; (void)&L::r"),
    ("unnamed", "struct L { static int r() __asm__(\"hook\") { return 50; } }; (void)sizeof(L)"),
    (
        "nested",
        "struct L { struct M { static int r() __asm__(\"hook\") { return 50; } }; };\n\
         (void)&L::M::r",
    ),
    (
        "in-a-lambda",
        "auto l = [] { struct L { static int r() __asm__(\"hook\") { return 50; } };\n\
         return &L::r; }; (void)l",
    ),
];

/// Published by the first form of WP-609, 50 for 7: the member has no unit of
/// its own, so the unit of the function around it has the mark. The one pass
/// publishes these four images, which the old loop refuses (WP-1018).
#[test]
fn a_local_member_with_a_label_marks_the_function_around_it() {
    for (name, user) in LOCAL_LABELS {
        let tag = format!("local-{name}");
        one_image(&tag, LOCAL_LABEL, user, HOOK);
        one_image_in_the_old_loop(&tag, LOCAL_LABEL, user, HOOK, "derived_only_post");
    }
    // Without the label nothing can name it, and the program moves.
    let user = LOCAL_LABELS[0].1.replace("__asm__(\"hook\") ", "");
    let dep = CANDIDATE.replace("@ENTITY@", LOCAL_LABEL).replace("@USE@", &user);
    let main = format!(
        "{CHOSEN}int main() {{ int x = legacy::h(legacy::S()); return hook ? hook() : x; }}\n"
    );
    for standard in STANDARDS {
        let end = migrate("local-plain", standard, BY_LADDERS, &dep, &main);
        assert_eq!(end.exits, (7, Some(7)), "{standard}: {}", end.out);
    }
}

/// A member function that is not static has the object as an argument, so the
/// label is not that of `int hook()` to the front end, and the image does not
/// compile: refused all the same. The one pass publishes this image, which the
/// old loop refuses (WP-1018).
#[test]
fn a_local_member_that_is_not_static_marks_too() {
    let [dep, main] = chosen(LOCAL_LABEL, &LOCAL_LABELS[0].1.replace("static ", ""), HOOK);
    for standard in STANDARDS {
        for (mode, options) in [("ladders", BY_LADDERS), ("ordinary", &[ORDINARY])] {
            let end = migrate(&format!("local-object-{mode}"), standard, options, &dep, &main);
            assert_eq!(end.exits, (7, None), "{mode} {standard}: {}", end.patch);
        }
    }
}

/// A stated limit of the one pass (WP-1018) of another kind: the image has two
/// functions with the label `hook`, and Clang rejects it only when it generates
/// code. The front end's reading, which is all that the one pass asks for,
/// accepts it, and the equal outcome digest overrules the row of the records.
/// GCC compiles the image, which returns 7 as before. The test turns when the
/// digest covers a definition with an assembler label that only one image has.
#[test]
fn limit_label_twice_in_one_image_is_no_error_to_the_front_end() {
    let [dep, main] = chosen(LOCAL_LABEL, &LOCAL_LABELS[0].1.replace("static ", ""), HOOK);
    let row = "DerivedOnlyPost acme::g<acme::S>()::<definition>";
    for standard in STANDARDS {
        let std = format!("-std={standard}");
        let run = |root: &Path, vfs: Option<&Path>| {
            let Some(vfs) = vfs else { return exit(root, standard, None) };
            let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
            let id = |of: &Value, key| Digest::from_hex(get_str(of, key).unwrap()).unwrap();
            let [unit] = rows(&summary, "units") else { panic!("{summary:?}") };
            let store = Store::open(&root.join("store"), Access::Shared).unwrap();
            let [plan, unit] = [id(&summary, "plan"), id(unit, "observer")];
            let shard = store.read_shard(&plan, Phase::Verify, 1 << 63, &unit).unwrap().unwrap();
            assert_eq!(Shard::from_bytes(&shard).unwrap().outcome.status, Status::Ok);

            let clang = |more: &[&str]| {
                let mut clang = oracle::oracle().link();
                clang.args([std.as_str(), "-w"]).args(more).arg("-ivfsoverlay").arg(vfs);
                clang.arg(root.join("src/m.cpp")).arg("-o").arg(root.join("after"));
                clang.output().unwrap()
            };
            assert!(clang(&["-fsyntax-only"]).status.success());
            let refused = clang(&[]);
            let said = String::from_utf8_lossy(&refused.stderr);
            let twice = "definition with same mangled name 'hook' as another definition";
            assert!(said.contains(twice), "{said}");

            let image = write_image(root, get_str(&summary, "overlay").unwrap());
            for mut gcc in gccs() {
                let program = root.join("after-gcc");
                gcc.args([std.as_str(), "-w", "-I"]).arg(root.join("src")).arg(image.join("m.cpp"));
                let out = gcc.arg("-o").arg(&program).output().unwrap();
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                assert_eq!(proc::program(&program).status().unwrap().code(), Some(7), "{gcc:?}");
            }
            refused.status.code().unwrap()
        };
        let end = migrate_and("local-object-one-pass", standard, &ONE_PASS, "", &dep, &main, run);
        assert_eq!(end.exits, (7, Some(1)), "7, and Clang's exit status: {}", end.out);
        end.tells(Some(row));
    }
}

/// The judged engine publishes none of the shapes above, whose images are WRONG
/// (50 for 7, or 7 for 50) but for the one that does not compile: whether the
/// program finds the definition that the image after the move has or misses the one
/// that goes.
#[test]
fn the_judged_engine_refuses_a_definition_of_one_image() {
    let _back_out = back_out::back_out();
    let mut programs = Vec::new();
    for &(name, entity, user, body) in ENTITIES.iter().chain(&NOT_RECORDED_ENTITIES) {
        programs.push((name.to_owned(), entity, user.to_owned(), body));
    }
    let label = "return hook ? hook() : 7;";
    for (name, user) in LOCAL_LABELS {
        programs.push((format!("local-{name}"), LOCAL_LABEL, user.to_owned(), label));
    }
    // The image does not compile, see above.
    let object = LOCAL_LABELS[0].1.replace("static ", "");
    programs.push(("local-object".to_owned(), LOCAL_LABEL, object, label));
    let of = |goes: bool, entity: &str, user: &str, body: &str| {
        let dep = CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", user);
        let dep = dep.replace("@VLA@", VLA);
        if goes {
            let dep = dep.replace("namespace acme", "namespace legacy");
            (dep, format!("{STAYING_CALL}int main() {{ int x = h(legacy::S()); {body} }}\n"))
        } else {
            (dep, format!("{CHOSEN}int main() {{ int x = legacy::h(legacy::S()); {body} }}\n"))
        }
    };
    let goes = |name: &str| matches!(name, "constructor" | "label" | "local-member");
    let programs = programs.iter().flat_map(|(name, entity, user, body)| {
        let comes = (name, 7, of(false, entity, user, body));
        [comes].into_iter().chain(goes(name).then(|| (name, 50, of(true, entity, user, body))))
    });
    for (name, value, (dep, main)) in programs {
        for standard in STANDARDS {
            let tag = format!("wp609-engine-{name}-{value}-{standard}");
            let extra = [("dep/d.h", &dep[..])];
            let run = migrate_at(standard, &tag, &main, &extra, "", &["--judged-control"], None);
            // An array of variable length is recorded in neither image. When
            // everything in the reader stays (WP-636), it is `unchanged` all the
            // same, with a label too: `hook` names nothing that moves (WP-921).
            // Nothing is published, so the value is that of the program itself.
            let end = (run.stop(), &run.patch[..], run.code);
            assert_eq!(end, ("base_verified", "", value), "{tag}");
            let census = get_field(&run.summary, "stayer_census").unwrap();
            assert_eq!(get_u64(census, "movers"), Some(0), "{tag}");
            refused_an_image(&tag, &run.summary);
        }
    }
}

/// Refused; right in this program, 7 and 7: `main` names the definition and
/// never reaches it, or nothing refers to its label. A definition that one
/// image alone emits changes what the object file defines, and a weak
/// reference or another file can refer to it, as above.
#[test]
fn a_definition_of_one_image_is_refused_also_where_the_program_is_right() {
    for (name, entity, user, body) in ENTITIES {
        let body = format!("if (x == 7) return 7; {body}");
        one_image(&format!("unreached-{name}"), entity, user, &body);
    }
    for (name, entity, user, _) in &ENTITIES[..2] {
        one_image(&format!("unnamed-{name}"), entity, user, "return x;");
    }
    // A block-scope declaration and a friend. Not called: the friend is inline and
    // nothing emits it, so only the row of WP-631 is there. And the friend that does what
    // the program does without it.
    let (_, entity, user, body) = ENTITIES[4];
    let unnamed = body.replace("return hook ? hook(0) : 7", "return x");
    one_image("unnamed-block-scope", entity, user, &unnamed);
    let seven = entity.replace("return 50", "return 7");
    one_image("same-block-scope", &seven, user, body);
    // The function that the program names is in another file, not weak.
    let dep = CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", user);
    let main = format!(
        "{CHOSEN}int main() {{ if (legacy::h(legacy::S()) == 7) return 7;\n\
         extern int hook(int); return hook(0); }}\n"
    );
    let extra = [("dep/d.h", &dep[..]), ("b.cpp", "int hook(int) { return 7; }\n")];
    for standard in STANDARDS {
        let tag = format!("wp609-other-file-{standard}");
        let run = migrate_at(standard, &tag, &main, &extra, "", LADDERS, None);
        assert_eq!((run.code, &run.patch[..]), (7, ""), "{tag}");
    }
}

/// The same move without a label.
#[test]
fn a_definition_of_one_image_that_nothing_can_name_is_published() {
    let plain = "template <class T> struct Reg { static int r() { return 50; } };";
    let dep = CANDIDATE.replace("@ENTITY@", plain).replace("@USE@", "(void)&Reg<T>::r");
    let main = format!("{CHOSEN}int main() {{ return legacy::h(legacy::S()); }}\n");
    for standard in STANDARDS {
        let end = migrate("plain", standard, BY_LADDERS, &dep, &main);
        assert_eq!(end.exits, (7, Some(7)), "{standard}: {}", end.out);
    }
}

/// A right move, 7 and 7, that is lost until WP-711 compares the definitions
/// of both images: a friend that nothing calls. The row is the one of WP-631,
/// which a friend has that a declaration outside its class names.
#[test]
fn lost_move_a_friend_of_one_image_that_nothing_calls_is_refused() {
    let (_, entity, user, _) = ENTITIES[2];
    let dep = CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", user);
    let main = format!("{CHOSEN}int main() {{ return legacy::h(legacy::S()); }}\n");
    for standard in STANDARDS {
        let end = migrate("uncalled", standard, BY_LADDERS, &dep, &main);
        assert_eq!(end.exits, (7, None), "{standard}: {}", end.patch);
        assert_eq!(end.frozen, ["verify_rejected"], "{standard}");
    }
}

/// The part of `legacy` that moves leaves the using-directive's reach, and the
/// operator of `fb` is found in its place, 50 for 7.
const DIRECTIVE: &str = "struct E {};\n\
    namespace fb { template <class T> bool operator==(const T &, const T &) { return false; } }\n\
    namespace legacy { bool operator==(const E &, const E &) { return true; } int s(); }\n\
    using namespace fb;\n\
    using namespace legacy;\n\
    struct L { E e; bool operator==(const L &) const = default; };\n\
    int main() { return L{} == L{} ? 7 : 50; }\n";

/// The run writes no using-directive for a destination that is declared
/// before the move. The gate refuses the image, which returns 50, and the
/// right move with the directive is lost until WP-647 writes it.
#[test]
fn a_missing_directive_of_a_declared_destination_is_refused() {
    for standard in ["c++20", "c++23"] {
        let run = |tag: &str, main: &str| {
            migrate_by_policy(tag, standard, BY_LADDERS, "stay legacy::s\n", "", main)
        };
        let end = run("declared", &format!("namespace acme {{ struct Z; }}\n{DIRECTIVE}"));
        assert_eq!(end.exits, (7, None), "{standard}: {}", end.patch);
        assert_eq!(end.frozen, ["verify_rejected"], "{standard}");
        let twin = run("undeclared", DIRECTIVE);
        assert_eq!(twin.exits, (7, Some(7)), "{standard}");
        assert!(twin.patch.contains("using namespace ::acme;"), "{}", twin.patch);
    }
}

/// The read-only header whose `g` declares `zk` at block scope with an attribute.
fn declares_with(attribute: &str, entity: &str) -> String {
    let user = format!("extern void zk() __attribute__(({attribute}))");
    CANDIDATE.replace("@ENTITY@", entity).replace("@USE@", &user)
}

/// `zk` is defined further down and inherits the attribute, in one image only:
/// 7 before the move and 50 after it. Clang joins the two also where a friend
/// declaration comes between them or is the definition. The front end does
/// not, so the declaration marks `g` without a definition. With GCC the
/// function has the attribute in both images, and the value is 50 in both.
#[test]
fn an_attribute_of_a_block_scope_declaration_is_refused_in_every_mode() {
    let _back_out = back_out::back_out();
    let sets_n = "@ENTITY@ }\nint main() { legacy::e(); return n; }";
    let sets_n = format!("int n = 7;\nnamespace acme {{ {sets_n}");
    let exits = "namespace acme { @ENTITY@ }\nint main() { legacy::e(); return 7; }";
    let befriended = "struct Set { friend void zk(); };";
    let stop = "extern \"C\" void _exit(int);";
    for (name, attribute, entity, rest) in [
        ("later", "constructor", "void zk() { n = 50; }", &sets_n[..]),
        ("friend", "constructor", &format!("{befriended} void zk() {{ n = 50; }}"), &sets_n),
        (
            "friend-definition",
            "constructor",
            "struct Set { friend void zk() { n = 50; } };",
            &sets_n,
        ),
        ("destructor", "destructor", &format!("{befriended} void zk() {{ _exit(50); }}"), exits),
    ] {
        let dep = declares_with(attribute, stop);
        let rest = rest.replace("@ENTITY@", entity);
        let main = format!(
            "{CHOSEN}namespace legacy {{ inline int e() {{ return f(S(), 0); }} }}\n{rest}\n"
        );
        let extra = [("dep/d.h", &dep[..])];
        for standard in STANDARDS {
            for (mode, options) in ALL_MODES {
                let tag = format!("wp609-attribute-{name}-{mode}-{standard}");
                let run = migrate_at(standard, &tag, &main, &extra, "", options, None);
                assert_eq!((run.code, &run.patch[..]), (7, ""), "{tag}");
            }
        }
    }
}

/// Three right moves, 7 and 7, that are lost until WP-711 compares the
/// definitions of both images. The function that `g` declares with an attribute
/// is defined nowhere, in another file, or by a friend declaration of a class
/// template: that definition does not have the attribute. The front end finds
/// none for the declaration, as for the wrong programs above.
#[test]
fn lost_move_an_attribute_that_no_definition_inherits_is_refused() {
    let _back_out = back_out::back_out();
    let dep = declares_with("constructor", "");
    let undefined = format!("{CHOSEN}int main() {{ return legacy::h(legacy::S()); }}\n");
    let other = "int n = 1;\nnamespace acme { void zk() { n = 2; } }\n";
    let friend = format!(
        "{CHOSEN}namespace legacy {{ inline int e() {{ return f(S(), 0); }} }}\n\
         int n = 7;\nnamespace acme {{\n\
         template <class T> struct Set {{ friend void zk() {{ n = 50; }} }};\n\
         template struct Set<int>; }}\nint main() {{ legacy::e(); return n; }}\n"
    );
    for (name, main, other) in [
        ("nowhere", &undefined, None),
        ("another-file", &undefined, Some(("o.cpp", other))),
        ("friend-of-a-template", &friend, None),
    ] {
        let extra: Vec<_> = [("dep/d.h", &dep[..])].into_iter().chain(other).collect();
        for standard in STANDARDS {
            for (mode, options) in ALL_MODES {
                let tag = format!("wp609-attribute-{name}-{mode}-{standard}");
                let run = migrate_at(standard, &tag, main, &extra, "", options, None);
                assert_eq!((run.code, &run.patch[..]), (7, ""), "{tag}");
            }
        }
    }
}

/// `b.cpp` has a macro whose text WP-610 lets a reader accept, and a dependent
/// call that finds `acme::f` only when `S` moves. The equal texts answer for the
/// macro alone: the changed row of `pick` rejects the reader in every mode, and
/// `S` never moves. The site ladders and the judged engine leave all of `b.cpp`
/// where it is (WP-636) and publish the macro's new text. The image with all of
/// it moved returns 50, with Clang 19 and with GCC 13, at each of these
/// standards. Without `acme::f` the class moves too.
#[test]
fn a_reader_with_equal_texts_is_still_refused_by_a_changed_row() {
    let _back_out = back_out::back_out();
    let macros = "#pragma once\nint check(const char *text, int value);\n\
        #define EXPECT(V) check(#V, V)\n\
        namespace legacy { namespace detail {\n\
        inline int Take(int) { return 3; }\ninline int Take(long) { return 4; }\n} }\n\
        #define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))\n";
    let library = "#include \"t.h\"\nint check(const char *text, int value) { return text[0] ? value : -1; }\n";
    let main = "#include \"t.h\"\nint b();\nint main() { return EXPECT_TAKE(1) + b() - 7; }\n";
    let reader = "#include \"t.h\"\n#include \"dep/d.h\"\n\
        namespace legacy { struct S { }; inline int f(S, long) { return 0; } }\n\
        template <class T> int pick(T t) { return f(t, 0); }\n\
        int b() { legacy::S s; return EXPECT_TAKE(1) + EXPECT_TAKE(1L) + pick(s) - 3; }\n";
    for standard in STANDARDS {
        for (mode, options) in ALL_MODES {
            for (name, finds) in [("f", true), ("g", false)] {
                let dep = format!(
                    "namespace acme {{ template <class T> int {name}(T, int) {{ return 50; }} }}\n"
                );
                let extra =
                    [("t.h", macros), ("lib.cpp", library), ("b.cpp", reader), ("dep/d.h", &dep)];
                let tag = format!("wp609-equal-texts-{name}-{mode}-{standard}");
                let run = migrate_at(standard, &tag, main, &extra, "", options, None);
                assert_eq!(run.code, 0, "{tag}");
                let added: Vec<_> = run.patch.lines().filter(|l| l.starts_with('+')).collect();
                let moves =
                    |text: &str| added.iter().any(|l| l.contains("acme") && l.contains(text));
                let written = (moves("EXPECT("), moves("struct S"));
                assert_eq!(written, (true, !finds), "{tag}: {}", run.patch);
                if finds && mode == "judged" {
                    // The comparison names the function first (WP-799).
                    let kept = [
                        "emitted: legacy::f(legacy::S, long)",
                        "finding: DerivedChanged: all of b.cpp: legacy::S",
                    ];
                    assert_eq!(causes(&run.root, &run.summary), kept, "{tag}");
                    same_value(standard, &run.root, &run.summary, 0);
                }
            }
        }
    }
}
