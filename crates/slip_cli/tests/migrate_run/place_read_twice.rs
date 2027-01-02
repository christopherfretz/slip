//! A place that one unit reads more than once: one line of a file that is included in two class
//! bodies (WP-1132, `spec/landed/migrate/WP-1132.md`, `spec/verify.md` §10.2). Each program is a
//! directory in `place_read_twice/`, all of it owned; a file `<program>.steps` beside it is its
//! steps file.
use super::conflict_list::{at, items, readers, strings, what};
use super::wp463_ladders::rows;
use super::*;
use std::ffi::OsStr;

const PROGRAMS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/migrate_run/place_read_twice");

struct Ran {
    program: String,
    root: case_scratch::Scratch,
    units: Vec<String>,
    code: i32,
    said: String,
    summary: Value,
    patch: String,
}

fn run(program: &str, judgments: u64) -> Ran {
    let root = test_root(&format!("place-read-twice-{program}-{judgments}"));
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let mut files: Vec<String> = Vec::new();
    for file in fs::read_dir(Path::new(PROGRAMS).join(program)).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), src.join(file.file_name())).unwrap();
        files.push(file.file_name().into_string().unwrap());
    }
    files.sort_unstable();
    let unit = |f: &&String| Path::new(f).extension().is_some_and(|ext| ext == "cpp");
    let units: Vec<_> = files.iter().filter(unit).cloned().collect();
    let names: Vec<&str> = units.iter().map(String::as_str).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &names, "c++20");
    let judgments = judgments.to_string();
    let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "neu"]);
    args.extend(os(&["--placement-assumptions", "--judged-control", "--judge-rounds", &judgments]));
    args.extend(os(&["--outcome-digest", "only", "--unlisted-readonly"]));
    let paths = [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--relative-to", src),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", root.join("summary.json")),
    ];
    args.extend(paths.into_iter().flat_map(|(flag, path)| [flag.into(), path.into()]));
    let steps = Path::new(PROGRAMS).join(format!("{program}.steps"));
    if steps.exists() {
        args.extend(["--steps".into(), steps.into()]);
    }
    let (code, out, err) = run_slip_switched(&args, Some("1"), None);
    let said = format!("{out}\n{err}");
    let summary = fs::read(root.join("summary.json")).unwrap_or_else(|_| panic!("{said}"));
    let summary = json::parse(&summary).unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    Ran { program: program.to_owned(), root, units, code, said, summary, patch }
}

impl Ran {
    /// The image is published in judgment `judgment`, and compiles.
    fn published(self, judgment: usize) -> Self {
        let Self { program, root, units, code, said, summary, patch } = &self;
        assert_eq!(*code, 0, "{program}: {said}");
        assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{program}: {said}");
        assert_eq!(rows(summary, "judge_passes").len(), judgment, "{program}: {said}");
        let units: Vec<&str> = units.iter().map(String::as_str).collect();
        let (src, vfs) = (root.join("src"), root.join("vfs.json"));
        wp343_compile_image(program, &src, &vfs, &units, patch);
        self
    }

    /// The program prints `expected`, from the sources and from the published image.
    fn prints(self, expected: &str) -> Self {
        let (src, program) = (self.root.join("src"), self.root.join("prog"));
        let vfs = self.root.join("vfs.json");
        let image: &[&OsStr] = &["-ivfsoverlay".as_ref(), vfs.as_os_str()];
        for overlay in [&[], image] {
            let mut compiler = oracle::oracle().link();
            compiler.arg("-std=c++20").args(overlay);
            compiler.args(self.units.iter().map(|unit| src.join(unit)));
            let out = compiler.arg("-o").arg(&program).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{}: {said}\n{}", self.program, self.patch);
            let out = proc::built(&program).output().unwrap();
            let printed = String::from_utf8(out.stdout).unwrap();
            assert_eq!(printed, expected, "{} {overlay:?}\n{}", self.program, self.patch);
        }
        self
    }

    /// Nothing is published.
    fn refused(self) -> Self {
        let Self { program, code, said, summary, patch, .. } = &self;
        assert_eq!(*code, 1, "{program}: {said}");
        assert_eq!(get_str(summary, "stop_reason"), Some("conflicts"), "{program}: {said}");
        assert_eq!(patch, "", "{program}");
        self
    }

    /// The one item of the list is the name at line 1 of `file`: it is unobserved, and `unit` is
    /// among its readers.
    fn leaves_unobserved(self, file: &str, unit: &str) {
        let list = fs::read(self.root.join("rounds/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let [item] = items(&list) else { panic!("{}", self.said) };
        assert_eq!(what(item), ["proof", "slot", "gap", "refused"], "{}", self.said);
        assert_eq!(get_str(item, "answer"), Some("Unobserved"), "{}", self.said);
        let (place, line, _) = at(item);
        assert_eq!((place, line), (file, 1), "{}", self.said);
        let units = strings(readers(item), "first");
        assert!(
            units.iter().any(|path| path.ends_with(&format!("/{unit}"))),
            "{units:?}: {}",
            self.said
        );
    }

    fn adds(&self, line: &str) {
        let added = format!("\n+{line}\n");
        assert!(self.patch.contains(&added), "{}: no `{line}` in\n{}", self.program, self.patch);
    }
}

/// The two class bodies are read by three units, and by one of them both. The bare
/// using-directive costs one judgment more, in the units of the definitions.
#[test]
fn wp1132_a_line_in_two_class_bodies_of_one_unit_is_published() {
    run("section-twice-in-a-unit-no-bare", 1).published(1);
    run("section-twice-in-a-unit", 5).published(2);
}

/// Forty such lines: the program that WP-1133 had for its open places. The second judgment is for
/// the bare `using namespace legacy;` of the two units with the definitions, as above.
#[test]
fn wp1132_a_section_read_in_two_classes_is_published() {
    run("section-of-forty-twice", 5).published(2).prints("1 1 0\n");
}

/// No unit reads a place twice here, and nothing else is the matter: as it was before.
#[test]
fn wp1132_places_that_are_read_once_end_as_before() {
    run("section-two-units", 5).published(2);
    run("section-one-class", 5).published(2);
    run("section-of-its-own", 5).published(2);
    run("control-two-sections", 5).published(1);
}

/// One class moves and the other stays, so the unqualified name would be right in one of the
/// two bodies only. What is written is right in both.
#[test]
fn wp1132_a_name_is_right_in_the_class_that_moves_and_in_the_one_that_stays() {
    let ran = run("two-namespaces-one-stays", 5).published(1);
    ran.adds("bool emitAdd(const ::neu::Info &);");
    ran.adds("namespace neu { namespace link {");
    assert!(!ran.patch.contains("namespace eval {"), "{}", ran.patch);
}

/// The line names one class in the first body and another in the second, before and after.
#[test]
fn wp1132_two_readings_that_name_two_entities_are_published() {
    for program in ["two-entities", "two-entities-one-stays"] {
        let ran = run(program, 1).published(1);
        assert!(!ran.patch.contains("+++ ops.inc"), "{program}: {}", ran.patch);
    }
}

/// The second class moves away from the one that its reading of the line names, and the first
/// does not. No text names both, so nothing is published.
#[test]
fn wp1132_a_place_without_a_text_for_both_readings_is_refused() {
    run("no-text-for-both", 5).refused();
}

/// The callee of a dependent call, in two class templates. One unit reads it twice and the other
/// once; both readings find one set of functions.
#[test]
fn wp1132_a_dependent_callee_that_is_read_twice_is_published() {
    let ran = run("dependent-callee", 5).published(1);
    ran.adds("static int get(T t) { return neu::pick(t, 1); }");
}

/// The line is all of the file, and no unit defines the function, so the classes stay. The
/// class that the line names moves, and both readings write its path.
#[test]
fn wp1132_a_file_that_one_unit_reads_twice_is_published() {
    run("section-twice-only", 1).published(1).adds("bool emitAdd(const neu::interp::Info &);");
}

/// A third class has a member of its own with the name, so its reading of the line makes no
/// claim. The unit is then no reader of the place that is asked for it, and its outcome digest
/// answers for the line: an offer of the two others would refuse the member.
#[test]
fn wp1132_a_member_reading_beside_two_others_is_published() {
    run("beside-a-member", 5).published(1).prints("1 1 7 8\n");
}

/// The same with a nested type, a local variable and a template parameter for the member.
#[test]
fn wp1132_a_local_reading_beside_two_others_is_published() {
    for program in ["beside-a-nested-type", "beside-a-local", "beside-a-parameter"] {
        run(program, 5).published(1).prints("1 1 7 8\n");
    }
}

/// One reading names the variable of the namespace and the other a member. The line is right
/// in both without an edit, but the unit has one claim there, which the member cannot confirm:
/// the records say that the name finds another entity. The outcome digest of each reader is
/// equal, which settles such a place (WP-1128), so the image is published. Before that rule it
/// was refused.
#[test]
fn wp1132_one_reading_of_the_namespace_and_one_of_a_member_is_published() {
    run("one-of-the-namespace", 5).published(1).prints("1 7 8\n");
}

/// A class that stays in the old namespace reads `legacy::Info`, and one of the new namespace the
/// global `Info`. With the line as it is written each would find what the other had, once
/// `legacy::Info` is moved. The obligations of the place do not say which reading had which, and
/// the image is refused by its outcome digest.
#[test]
fn wp1132_two_readings_that_would_swap_their_entities_are_refused() {
    run("two-that-would-swap", 5).refused();
}

/// The source is right, and the same text would be right in the image too. That nothing is
/// published is the stated limit of the spec ("Limits"), where only one unit has the member.
///
/// `main.cpp` reads the line twice with a claim, so it has an offer. `u.cpp` reads it in a third
/// class too, whose own member makes no claim: it has none, and leaves the place unobserved.
#[test]
fn gap_wp1132_a_member_reading_in_one_unit_only() {
    for judgments in [1, 5] {
        run("member-in-one-unit", judgments).refused().leaves_unobserved("line.inc", "u.cpp");
    }
}

/// The same two units, but `u.cpp` reads the line once with a claim beside the member's reading,
/// and not twice. One claim is an offer, so neither unit leaves the place unobserved. The member
/// does not confirm it, which the equal outcome digest settles, as in the test above of one unit.
#[test]
fn wp1132_one_claim_beside_a_member_reading_in_another_unit_is_published() {
    run("one-claim-beside-a-member", 5).published(1).prints("1 1 7\n");
}
