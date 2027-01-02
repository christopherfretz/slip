//! WP-1157, `spec/landed/migrate/WP-1157.md`: the search goes on from a round of steps by which
//! more readers gain than get worse. Whole runs that ended at their second judgment before.
use super::conflict_list::{items, readers, strings};
use super::wp463_ladders::rows;
use super::*;
use std::collections::BTreeSet;
use std::ffi::OsStr;

const GOES_ON: &str = "goes on from the image of judgment 2";

/// Two owned units find a namespace `sys` of their own at the directive of `uses.h`, and `m.cpp`
/// finds the one that moves, of which a part stays. The first image writes both names from the
/// root there, and the other two reject it. The round takes that back, with which `m.cpp` loses
/// `stays_sys`. The next form of that name in `m.cpp` cures it.
const DIRECTIVE: [(&str, &str); 5] = [
    (
        "ro/keep.h",
        "#pragma once\nnamespace legacy { namespace sys { inline int stays_sys() { return 4; } } }\n",
    ),
    (
        "src/own.h",
        "#pragma once\nnamespace legacy { namespace sys { inline int moving_sys() { return 2; } } }\n",
    ),
    ("src/uses.h", "using namespace sys;\n"),
    (
        "src/m.cpp",
        "#include \"../ro/keep.h\"\n#include \"own.h\"\n#include <cstdio>\nnamespace legacy {\n#include \
         \"uses.h\"\n}\nint user_b();\nint user_d();\nint main() {\n  std::printf(\"%d %d %d %d\\n\", \
         legacy::stays_sys(), legacy::moving_sys(), user_b(), user_d());\n}\n",
    ),
    (
        "src/b.cpp",
        "namespace sys { inline int b_sys() { return 7; } }\n#include \"uses.h\"\nint user_b() { \
         return b_sys(); }\n",
    ),
];

/// `u.h` needs `::acme::S` for `x.cpp`, where `acme::` is ambiguous. After the class that `c.cpp`
/// writes before it, that `::` is of the class. No form serves both. `g.cpp` has a name of its
/// own to cure.
const CONTESTED: [(&str, &str); 5] = [
    (
        "src/common.h",
        "#pragma once\nstruct C { int x; };\nnamespace legacy { struct S { int v; }; inline int k() { \
         return 0; } }\n",
    ),
    ("src/u.h", "inline int READ(TYPE legacy::S::*) { return 3; }\n"),
    (
        "src/x.cpp",
        "#include \"common.h\"\nnamespace other { namespace acme { int q(); } }\nusing namespace \
         other;\n#define TYPE int\n#define READ read_x\n#include \"u.h\"\nint x() { return \
         read_x(nullptr); }\n",
    ),
    (
        "src/g.cpp",
        "#include \"common.h\"\nnamespace other { namespace acme { int q(); } }\nusing namespace \
         other;\nint g() { return legacy::k(); }\n",
    ),
    (
        "src/c.cpp",
        "#include \"common.h\"\n#define TYPE C\n#define READ read_c\n#include \"u.h\"\nint c() { \
         return read_c(nullptr); }\n",
    ),
];

/// [`DIRECTIVE`] with its second unit like `b.cpp`.
fn directive() -> Vec<(String, String)> {
    let mut files = owned(&DIRECTIVE);
    let (_, b) = DIRECTIVE[4];
    let d = b.replace("b_sys", "d_sys").replace("user_b", "user_d").replace('7', "9");
    files.push(("src/d.cpp".into(), d));
    files
}

fn owned(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(name, text)| ((*name).into(), (*text).into())).collect()
}

struct Ran {
    root: case_scratch::Scratch,
    units: Vec<String>,
    code: i32,
    said: String,
    summary: Value,
}

fn run(tag: &str, files: &[(String, String)], rounds: u32) -> Ran {
    let root = test_root(&format!("wp1157-{tag}"));
    for dir in ["src", "ro"] {
        fs::create_dir(root.join(dir)).unwrap();
    }
    for (name, text) in files {
        fs::write(root.join(name), text).unwrap();
    }
    let units = files.iter().filter_map(|(name, _)| name.strip_prefix("src/"));
    let units: Vec<_> = units
        .filter(|name| Path::new(name).extension().is_some_and(|e| e == "cpp"))
        .map(str::to_owned)
        .collect();
    let src = root.join("src");
    let names: Vec<_> = units.iter().map(|unit| &**unit).collect();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &names);
    let mut args = os(&["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
    args.extend(os(&["--judged-control", "--judge-rounds", &rounds.to_string()]));
    args.extend(os(&[
        "--outcome-digest",
        "only",
        "--placement-assumptions",
        "--unlisted-readonly",
    ]));
    for (flag, path) in [
        ("--db", db),
        ("--owned", src.clone()),
        ("--relative-to", root.to_path_buf()),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--rounds-dir", root.join("rounds")),
        ("--summary", root.join("summary.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    let said = format!("{out}\n{err}");
    let summary = fs::read(root.join("summary.json")).unwrap_or_else(|_| panic!("{said}"));
    Ran { root, units, code, said, summary: json::parse(&summary).unwrap() }
}

impl Ran {
    /// What the program prints, built from the sources or from the published image.
    fn prints(&self, image: bool) -> String {
        let (program, vfs) = (self.root.join("prog"), self.root.join("vfs.json"));
        let overlay: &[&OsStr] = &["-ivfsoverlay".as_ref(), vfs.as_os_str()];
        let mut compiler = oracle::oracle().link();
        compiler.arg("-std=c++20").args(if image { overlay } else { &[] });
        compiler.args(self.units.iter().map(|unit| self.root.join("src").join(unit)));
        let out = compiler.arg("-o").arg(&program).output().unwrap();
        assert!(out.status.success(), "{image}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(proc::built(&program).output().unwrap().stdout).unwrap()
    }

    fn control(&self) -> &Value {
        let round = &rows(&self.summary, "rounds")[0];
        round.get("site_ladders").unwrap().get("judged_control").unwrap()
    }

    fn judgments(&self) -> Option<u64> {
        self.control().get("judgments").and_then(Value::as_u64)
    }

    /// The readers that got worse and that gained, for each trial.
    fn trials(&self) -> Vec<[usize; 2]> {
        let trials = rows(self.control(), "generations").iter().flat_map(|g| rows(g, "trials"));
        trials.map(|t| ["regressed", "improved"].map(|key| rows(t, key).len())).collect()
    }

    /// Nothing is published: the list, and its text.
    fn refused(&self) -> (Value, String) {
        let stop = get_str(&self.summary, "stop_reason");
        assert_eq!((self.code, stop), (1, Some("conflicts")), "{}", self.said);
        for file in ["final.patch", "vfs.json"] {
            assert!(!self.root.join(file).exists(), "{file}: {}", self.said);
        }
        let read = |name: &str| fs::read_to_string(self.root.join("rounds").join(name)).unwrap();
        let list = json::parse(read("conflicts.json").as_bytes()).unwrap();
        for of in [self.control(), &self.summary] {
            assert_eq!(of.get("got_worse"), list.get("got_worse"));
        }
        (list, read("conflicts.txt"))
    }

    fn log(&self) -> String {
        fs::read_to_string(self.root.join("rounds/run.log")).unwrap()
    }

    /// The readers that the items name, by file name.
    fn named(list: &Value) -> BTreeSet<String> {
        let all = items(list).iter().flat_map(|item| strings(readers(item), "first"));
        all.map(|main| main.rsplit('/').next().unwrap().to_owned()).collect()
    }
}

/// The counts of a kept round, and the file names of its `each`.
fn round(of: &Value) -> ([u64; 5], Vec<String>) {
    let keys = ["judgment", "gained", "readers", "steps_of_round", "still_refused"];
    let counts = keys.map(|key| of.get(key).and_then(Value::as_u64).unwrap());
    let each = rows(of, "each").iter().map(|r| get_str(r, "reader").unwrap());
    (counts, each.map(|main| main.rsplit('/').next().unwrap().to_owned()).collect())
}

/// §1: two units gain and one gets worse in the second judgment. The third one cures it, and its
/// image is published, also where the limit allows no more.
#[test]
fn wp1157_a_reader_that_a_kept_round_made_worse_is_cured_and_the_run_publishes() {
    for rounds in [3, 4] {
        let ran = run(&format!("cured-{rounds}"), &directive(), rounds);
        let stop = get_str(&ran.summary, "stop_reason");
        assert_eq!((ran.code, stop), (0, Some("refusal_free")), "{rounds}: {}", ran.said);
        assert_eq!((ran.judgments(), ran.trials()), (Some(3), vec![[1, 2], [0, 1]]), "{rounds}");
        assert_eq!(ran.prints(false), "4 2 7 9\n");
        assert_eq!(ran.prints(true), "4 2 7 9\n");
        assert!(ran.log().lines().any(|line| line.ends_with(GOES_ON)), "{}", ran.log());
    }
}

/// §1 and §2: at a limit of two judgments nothing is left for the cure. The run ends at its limit
/// with the list of the round's image, and publishes nothing.
#[test]
fn wp1157_at_the_limit_the_reader_that_got_worse_is_in_the_list() {
    let ran = run("limit", &directive(), 2);
    let (list, text) = ran.refused();
    assert_eq!(get_str(ran.control(), "stop"), Some("budget_exhausted"));
    assert_eq!((ran.judgments(), ran.trials()), (Some(2), vec![[1, 2]]));
    let why =
        "the judgments that `--judge-rounds` allows are used up; with more the search goes on";
    assert_eq!(get_str(&list, "why_stopped"), Some(why));
    assert_eq!(Ran::named(&list), BTreeSet::from(["m.cpp".to_owned()]), "{text}");
    let worse = list.get("got_worse").unwrap();
    assert_eq!(worse.get("kept"), Some(&Value::Bool(true)));
    let [kept] = rows(worse, "rounds") else { panic!("{worse:?}") };
    assert_eq!(round(kept), ([2, 2, 1, 2, 1], vec!["m.cpp".to_owned()]));
    let said = "got worse: 1 reader(s), and 2 gained, by a round of 2 step(s) at judgment 2; the \
                search went on from its image, and 1 of them are refused at the end\n";
    assert!(text.contains(said), "{text}");
}

/// §1 and §2: with a place that no form serves the search ends with nothing to propose, and
/// nothing is published. The list names the reader that is still refused, and not the one that a
/// later round cured.
#[test]
fn wp1157_what_no_later_round_cures_is_not_published() {
    let ran = run("contested", &owned(&CONTESTED), 8);
    let (list, text) = ran.refused();
    assert_eq!(get_str(ran.control(), "stop"), Some("rejected"));
    assert_eq!((ran.judgments(), ran.trials()), (Some(2), vec![[1, 2]]));
    assert_ne!(get_str(&list, "why_stopped"), None);
    assert!(!get_str(&list, "why_stopped").unwrap().contains("made readers worse"), "{text}");
    assert_eq!(Ran::named(&list), BTreeSet::from(["c.cpp".to_owned()]), "{text}");

    let ran = run("both", &[directive(), owned(&CONTESTED)].concat(), 8);
    let (list, text) = ran.refused();
    assert_eq!((ran.judgments(), ran.trials()), (Some(3), vec![[2, 4], [0, 1]]), "{text}");
    assert_eq!(Ran::named(&list), BTreeSet::from(["c.cpp".to_owned()]), "{text}");
    let worse = list.get("got_worse").unwrap();
    let [kept] = rows(worse, "rounds") else { panic!("{worse:?}") };
    assert_eq!(round(kept), ([2, 4, 2, 4, 1], vec!["c.cpp".to_owned()]), "{text}");
}
