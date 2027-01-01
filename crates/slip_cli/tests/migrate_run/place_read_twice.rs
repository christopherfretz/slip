//! A place that one unit reads more than once: one line of a file that is included in two class
//! bodies (WP-1132, `spec/landed/migrate/WP-1132.md`, `spec/verify.md` §10.2). Each program is a
//! directory in `place_read_twice/`, all of it owned; a file `<program>.steps` beside it is its
//! steps file.
use super::wp463_ladders::rows;
use super::*;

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

    /// Nothing is published.
    fn refused(self) -> Self {
        let Self { program, code, said, summary, patch, .. } = &self;
        assert_eq!(*code, 1, "{program}: {said}");
        assert_eq!(get_str(summary, "stop_reason"), Some("conflicts"), "{program}: {said}");
        assert_eq!(patch, "", "{program}");
        self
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
