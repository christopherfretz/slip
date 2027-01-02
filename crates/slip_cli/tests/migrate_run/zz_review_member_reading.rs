//! Review probe (WP-1132): a line that two class bodies read as a name of the moved namespace
//! and a third reads as its own member.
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

}

/// Published at the base of WP-1132; the member reading makes no claim.
#[test]
fn zz_wp1132_a_member_reading_beside_two_others_is_published() {
    run("zz-member-reading", 5).published(1);
}
