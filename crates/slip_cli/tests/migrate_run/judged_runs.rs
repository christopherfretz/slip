//! The runs of the judged engine that several test modules share: one program
//! from its texts, below `dep/` read-only. It returns 0 from the sources and
//! from each published image, with Clang 19, GCC 14, and GCC 13 where it is
//! installed.
use super::wp463_ladders::{report, rows};
use super::wp636_stays::same_value;
use super::*;

/// The namespace that moves in [`run`], and where it goes.
const LLVM: [&str; 2] = ["llvm", "mason"];

pub(super) struct Ran {
    pub(super) root: case_scratch::Scratch,
    pub(super) summary: Value,
    pub(super) out: String,
}

/// What a run ends with.
#[derive(Debug, PartialEq)]
pub(super) struct End<'a> {
    pub(super) stop: &'a str,
    pub(super) stayers: Vec<&'a str>,
    pub(super) movers: u64,
    pub(super) plans: usize,
    pub(super) judgments: u64,
}

fn name(unit: &Value) -> &str {
    get_str(unit, "name").unwrap()
}

impl Ran {
    /// The units of the run's own files that stay, by name.
    fn stayers(&self) -> Vec<&str> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let mut names: Vec<_> = rows(census, "rows").iter().map(name).collect();
        names.sort_unstable();
        names
    }

    pub(super) fn end(&self) -> End<'_> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        End {
            stop: get_str(&self.summary, "stop_reason").unwrap(),
            stayers: self.stayers(),
            movers: get_u64(census, "movers").unwrap(),
            plans: 1 + rows(report(&self.summary), "replans").len(),
            judgments: get_u64(report(&self.summary), "judge_rounds").unwrap(),
        }
    }

    pub(super) fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }
}

pub(super) fn units<'a>(files: &[(&'a str, &str)]) -> Vec<&'a str> {
    let names = files.iter().map(|f| f.0);
    names.filter(|name| Path::new(name).extension().is_some_and(|e| e == "cpp")).collect()
}

/// One run of the engine from `llvm` to `mason`. The files below `dep/` are
/// read-only.
pub(super) fn run(tag: &str, files: &[(&str, &str)], policy: &str, standard: &str) -> Ran {
    run_with(LLVM, tag, files, policy, &JUDGED, standard)
}

/// The same between two other namespaces, `names`.
pub(super) fn run_between(
    names: [&str; 2],
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    standard: &str,
) -> Ran {
    run_with(names, tag, files, policy, &JUDGED, standard)
}

/// The options of the one pass that the digest judges.
pub(super) const JUDGED: [&str; 5] =
    ["--judged-control", "--outcome-digest", "only", "--judge-rounds", "40"];

/// A run with the options `mode`.
pub(super) fn run_with(
    names: [&str; 2],
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    mode: &[&str],
    standard: &str,
) -> Ran {
    let compiler = oracle::oracle().as_command_word();
    run_as(compiler, names, tag, files, policy, mode, standard)
}

/// The same with `compiler` as the first word of each command.
pub(super) fn run_as(
    compiler: &Path,
    names: [&str; 2],
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    mode: &[&str],
    standard: &str,
) -> Ran {
    let (code, ran) = run_to_end(compiler, names, tag, files, policy, mode, standard);
    assert_eq!(code, Some(0), "{}", ran.out);
    ran
}

/// The same for a run that may end without an image, with its exit code.
pub(super) fn run_to_end(
    compiler: &Path,
    [from, to]: [&str; 2],
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    mode: &[&str],
    standard: &str,
) -> (Option<i32>, Ran) {
    let root = test_root(&format!("judged-run-{tag}-{standard}{}", mode.concat()));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let units = units(files);
    let cdb = write_cdb_standard(&src, compiler, &units, standard);
    fs::write(root.join("policy"), policy).unwrap();
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", from, "--to", to, "-j", "1"]);
    command.args(one_pass::given(&os(mode)));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    back_out::add_to(&mut command);
    command.env("SLIP_HARNESS", "1");
    let out = command.output().unwrap();
    let mut said = String::from_utf8_lossy(&out.stdout).into_owned();
    said += &String::from_utf8_lossy(&out.stderr);
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    same_value(standard, &root, &summary, 0);
    (out.status.code(), Ran { root, summary, out: said })
}
