//! WP-1008, `spec/landed/migrate/WP-1008.md`: the readers of what stays read their
//! definition sets again in the workers. How many do so at once changes nothing.
use super::wp463_ladders::rows;
use super::*;

/// `zero` moves, and the declaration that writes it declares `Common` too. So with
/// `Common` declared to stay it is held, and each reader of the header reads the set
/// of `pick` again.
const HEADER: &str = "#pragma once
namespace legacy {
inline struct Common { int v; } zero{0};
template<class T> int pick(T t) { return int(t); }
inline int pick(int t) { return t; }
}
template<class T> int use(T t) { return legacy::pick(t); }
";
const UNITS: [&str; 8] = ["a.cpp", "b.cpp", "c.cpp", "d.cpp", "e.cpp", "f.cpp", "g.cpp", "m.cpp"];
/// A use of `Common` that moves. Without one, the call in `use` has no answer in the
/// image and the run ends with a list.
const VALUE: &str = "namespace legacy { inline int value(const Common &c) { return c.v; } }\n";
pub(super) const STAY: &str = "stay legacy::Common\n";
/// What a run says of the step.
const STEP: &str = "slip: definition sets: re-read ";

pub(super) struct Ended {
    pub code: Option<i32>,
    /// The patch, the image, the list and the output, if there is one, and the
    /// summary without what is [`measured`].
    files: [Option<String>; 5],
    /// The lines of the step.
    said: Vec<String>,
}

/// Times and sizes, which two runs never share.
fn measured(key: &str) -> bool {
    key == "seconds" || ["_ns", "_rss_max", "_rss_sum"].iter().any(|end| key.ends_with(end))
}

fn without_measures(v: &Value) -> Value {
    match v {
        Value::Object(fields) => {
            let kept = fields.iter().filter(|(key, _)| !measured(key));
            Value::Object(kept.map(|(key, v)| (key.clone(), without_measures(v))).collect())
        }
        Value::Array(rows) => Value::Array(rows.iter().map(without_measures).collect()),
        other => other.clone(),
    }
}

fn run(root: &Path, more: &str, steps: &str, jobs: usize) -> Ended {
    let mut files = vec![("common.h".to_owned(), format!("{HEADER}{more}"))];
    for unit in UNITS {
        let name = unit.strip_suffix(".cpp").unwrap();
        let main = if name == "m" { "int main() { return 0; }\n" } else { "" };
        let text = format!(
            "#include \"common.h\"\nnamespace legacy {{ int of_{name}(int x) {{ Common c{{x}}; \
             return c.v + pick(x) + use(2L); }} }}\n{main}"
        );
        files.push((unit.to_owned(), text));
    }
    run_files(root, &files, steps, jobs, &[])
}

/// Runs the program in `root`, where nothing is left of the run before.
pub(super) fn run_files(
    root: &Path,
    files: &[(String, String)],
    steps: &str,
    jobs: usize,
    options: &[&str],
) -> Ended {
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let units: Vec<_> = files
        .iter()
        .map(|(name, _)| &**name)
        .filter(|name| Path::new(name).extension().is_some_and(|e| e == "cpp"))
        .collect();
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, "c++20");
    let policy = root.join("policy");
    fs::write(&policy, steps).unwrap();
    let out = root.join("out");
    if out.exists() {
        fs::remove_dir_all(&out).unwrap();
    }
    fs::create_dir(&out).unwrap();
    let mut command = proc::program(slip_bin());
    // The option alone bounds the workers here, not the slots or the memory that the
    // machine has left.
    command.env_remove("MAKEFLAGS").env("SLIP_HARNESS", "1");
    command.args(["migrate", "run", "--from", "legacy", "--to", "acme", "--judged-control"]);
    command.args(["--outcome-digest", "only", "--memory", "0"]);
    command.args(["-j", &jobs.to_string()]).args(options);
    for (option, path) in [
        ("--policy", policy),
        ("--db", db),
        ("--owned", src.clone()),
        ("--readonly", dep),
        ("--relative-to", src),
        ("--store", out.join("store")),
        ("--summary", out.join("summary.json")),
        ("--patch", out.join("final.patch")),
        ("--vfs", out.join("vfs.json")),
        ("--rounds-dir", out.join("rounds")),
    ] {
        command.arg(option).arg(path);
    }
    let ran = command.output().unwrap();
    let [stdout, stderr] = [&ran.stdout, &ran.stderr].map(|b| String::from_utf8_lossy(b));
    let read = |name: &str| fs::read_to_string(out.join(name)).ok();
    let summary = read("summary.json").unwrap_or_else(|| panic!("{stdout}\n{stderr}"));
    let summary = without_measures(&json::parse(summary.as_bytes()).unwrap());
    // Nothing of the step is left in the store of the run.
    assert_eq!(fs::read_dir(out.join("store/tmp")).unwrap().count(), 0, "{stderr}");
    Ended {
        code: ran.status.code(),
        files: [
            read("final.patch"),
            read("vfs.json"),
            read("rounds/conflicts.json"),
            Some(stdout.into_owned()),
            Some(format!("{summary:?}")),
        ],
        said: stderr.lines().filter(|l| l.starts_with(STEP)).map(str::to_owned).collect(),
    }
}

impl Ended {
    fn published(&self, moved: &str) {
        let [patch, _, list, out, _] = &self.files;
        let out = out.as_ref().unwrap();
        assert_eq!((self.code, list), (Some(0), &None), "{out}");
        assert!(patch.as_ref().unwrap().contains("+namespace acme {"), "{out}");
        assert!(out.starts_with(moved), "{out}");
    }

    fn listed(&self) {
        let [patch, image, list, out, _] = &self.files;
        assert_eq!((self.code, patch, image), (Some(1), &None, &None), "{out:?}");
        assert!(list.as_ref().unwrap().contains("Unobserved"), "{list:?}");
    }
}

/// The most readers that were read at the same time.
fn at_once(ended: &Ended) -> usize {
    let n = UNITS.len();
    let [start, end] = &ended.said[..] else { panic!("one step: {:?}", ended.said) };
    assert_eq!(*start, format!("{STEP}0 of {n} readers"));
    let rest = end.strip_prefix(&format!("{STEP}{n} of {n} readers in ")).unwrap();
    let (_, most) = rest.split_once(" s, at most ").unwrap();
    most.strip_suffix(" at once").unwrap().parse().unwrap()
}

#[test]
fn wp1008_one_worker_and_eight_give_the_same_run() {
    for (tag, more) in [("published", VALUE), ("listed", "")] {
        let root = test_root(&format!("wp1008-{tag}"));
        let serial = run(&root, more, STAY, 1);
        assert_eq!(at_once(&serial), 1, "{tag}");
        if more.is_empty() {
            serial.listed();
        } else {
            serial.published("moved 9/13, declared stays 1,");
        }
        for jobs in [4, 8] {
            let parallel = run(&root, more, STAY, jobs);
            assert!((2..=jobs).contains(&at_once(&parallel)), "{tag} {jobs}: {:?}", parallel.said);
            assert_eq!(serial.code, parallel.code, "{tag} {jobs}");
            for (one, many) in serial.files.iter().zip(&parallel.files) {
                assert_eq!(one, many, "{tag} {jobs}");
            }
        }
    }
}

/// Nothing stays, so nobody is asked again.
#[test]
fn wp1008_nothing_stays_and_no_reader_is_read_again() {
    let root = test_root("wp1008-none");
    let ended = run(&root, VALUE, "", 4);
    assert!(ended.said.is_empty(), "{:?}", ended.said);
    ended.published("moved 13/13,");
}

/// `HEADER` with what moves in an opening of its own, and one reader for each `k<n>`
/// in which `acme::` is ambiguous: `::acme::k<n>()` is a repair of its file alone. The
/// file `u.h` needs the same repair for `a.cpp`, but after the class that `c.cpp` writes
/// before it, `::` is of the class. So that one unit of the batch makes `c.cpp` wrong.
pub(super) fn repairs(good: usize) -> Vec<(String, String)> {
    let ambiguous = "#include \"common.h\"\nnamespace other { namespace acme { int q(); } }\n\
                     using namespace other;\n";
    let reader = |name: &str, before: &str, ty: &str| {
        let text = format!(
            "{before}#define TYPE {ty}\n#define READ read_{name}\n#include \"u.h\"\n\
             int {name}() {{ return read_{name}(nullptr); }}\n"
        );
        (format!("{name}.cpp"), text)
    };
    let functions: Vec<_> =
        (0..good).map(|n| format!("inline int k{n}() {{ return {n}; }}\n")).collect();
    let functions = functions.concat();
    let moving = "struct C { int x; };\nnamespace legacy {\nstruct S { int v; };\n";
    let mut files = vec![
        ("common.h".to_owned(), format!("{HEADER}{VALUE}{moving}{functions}}}\n")),
        ("u.h".to_owned(), "inline int READ(TYPE legacy::S::*) { return 3; }\n".to_owned()),
        reader("a", ambiguous, "int"),
        reader("c", "#include \"common.h\"\n", "C"),
        ("m.cpp".to_owned(), "int main() { return 0; }\n".to_owned()),
    ];
    files.extend((0..good).map(|n| {
        let text = format!("{ambiguous}int g{n}() {{ return legacy::k{n}(); }}\n");
        (format!("g{n}.cpp"), text)
    }));
    files
}

/// How often readers were read again.
fn starts(ended: &Ended) -> usize {
    ended.said.iter().filter(|line| line.starts_with(&format!("{STEP}0 of "))).count()
}

/// WP-1048, `spec/landed/migrate/WP-1048.md`: the readers are not asked again for each
/// unit of a refuted batch. What the search finds is what single projections gave.
#[test]
fn wp1048_a_refuted_batch_reads_no_reader_again_for_each_unit() {
    let mut runs = Vec::new();
    for good in [4, 8] {
        let root = test_root(&format!("wp1048-batch-{good}"));
        let files = repairs(good);
        let [serial, parallel] = [1, 4].map(|jobs| run_files(&root, &files, STAY, jobs, &[]));
        assert_eq!(serial.files, parallel.files, "{good}");
        let summary = fs::read(root.join("out/summary.json")).unwrap();
        let summary = json::parse(&summary).unwrap();
        let round = &rows(&summary, "rounds")[0];
        let control = round.get("site_ladders").unwrap().get("judged_control").unwrap();
        // The batch, and then what is left without the one unit that is refuted.
        let [generation] = rows(control, "generations") else { panic!("{control:?}") };
        let trials: Vec<_> = rows(generation, "trials")
            .iter()
            .map(|t| {
                ["units", "regressed", "exact"].map(|key| match t.get(key).unwrap() {
                    Value::Array(rows) => rows.len(),
                    Value::Object(fields) => fields.len(),
                    other => panic!("{key}: {other:?}"),
                })
            })
            .collect();
        assert_eq!(trials, [[good + 1, 1, 1], [good, 0, 0]], "{control:?}");
        let states: Vec<_> =
            rows(control, "units").iter().map(|u| get_str(u, "state").unwrap()).collect();
        assert_eq!(states.iter().filter(|&&s| s == "refuted").count(), 1, "{states:?}");
        assert_eq!(states.iter().filter(|&&s| s == "accepted").count(), good, "{states:?}");
        assert_eq!(starts(&serial), starts(&parallel));
        runs.push(starts(&serial));
    }
    // Every image keeps the same unit back, so only the first one asks.
    assert_eq!(runs, [1, 1]);
}

/// With `--back-out` the class that `u.h` names stays, so that is another movement, and
/// each reader is read once more for it. The other repairs are published.
#[test]
fn wp1048_another_unit_that_stays_is_another_question() {
    let root = test_root("wp1048-back-out");
    let ended = run_files(&root, &repairs(4), STAY, 4, &["--back-out"]);
    assert_eq!((ended.code, &ended.files[2]), (Some(0), &None), "{:?}", ended.files[3]);
    assert_eq!(starts(&ended), 2, "{:?}", ended.said);
    let patch = ended.files[0].as_ref().unwrap();
    for n in 0..4 {
        assert!(patch.contains(&format!("+int g{n}() {{ return ::acme::k{n}(); }}")), "{patch}");
    }
}
