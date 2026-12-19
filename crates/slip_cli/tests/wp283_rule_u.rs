//! Rule U through the executable (`spec/verify.md` §5.5, `spec/edits.md`
//! §8.2): in a run with rules, an observer whose image is identical (it
//! read no overlay file, by path or by identity) and in which no rule
//! matched a key gets its verify job all the same, and is `unchanged`. Its
//! job's `rule_use` is still folded, so an observer that still declares the
//! old name is stale; and an observer in which a rule matched a key (an
//! owned entity that already had the new name) keeps its comparison's
//! verdict.
//!
//! Every tree is under the work root (`common::work_root()`); paths are
//! spelled as the directory entries are.

#![cfg(target_os = "linux")]

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use slip_model::edits::Piece;
use slip_model::editset::{EditSet, SetState};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");
const BOUND: Duration = Duration::from_mins(3);

struct Tree {
    root: case_scratch::Scratch,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let scratch =
            case_scratch::Scratch::from_root(common::work_root, &format!("rule-u-{name}")).unwrap();
        Tree { root: scratch.canonicalized().unwrap() }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// `cdb.json` compiling each of `units` (relative paths) as C++17.
    fn db(&self, units: &[&str]) {
        let dir = self.root.to_str().unwrap();
        let items: Vec<String> = units
            .iter()
            .map(|u| {
                format!(
                    "{{\"directory\": \"{dir}\", \"file\": \"{u}\", \"command\": \"clang++ \
                     -std=c++17 -c {u}\"}}"
                )
            })
            .collect();
        self.write("cdb.json", &format!("[\n{}\n]\n", items.join(",\n")));
    }

    fn slip(&self, args: &[&str]) -> Out {
        let mut cmd = proc::program(SLIP);
        cmd.args(args).current_dir(&*self.root);
        run_bounded(cmd)
    }

    fn plan(&self) -> String {
        let out = self.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
        assert_eq!(out.code(), Some(0), "{out:?}");
        out.value("plan").unwrap().to_owned()
    }

    /// `slip rename` of `f` to `renamed` over the plan, nothing written.
    fn rename(&self, plan: &str) -> Out {
        self.slip(&[
            "rename", "--plan", plan, "--from", "f", "--to", "renamed", "--owned", "src",
            "--store", "store", "-j", "2",
        ])
    }

    fn edit_set(&self, id: &str) -> EditSet {
        let p = self.path("store").join("edits").join(format!("{id}.edts"));
        EditSet::from_bytes(&std::fs::read(p).unwrap()).unwrap()
    }

    fn file_of(&self, set: &EditSet, rel: &str) -> Option<u64> {
        set.file_index(self.path(rel).to_str().unwrap().as_bytes())
    }

    /// `set` written to `name`; `slip check` of round 1 with it, the
    /// declared changes derived from it.
    fn check(&self, plan: &str, set: &EditSet, name: &str) -> Out {
        set.validate().unwrap();
        std::fs::write(self.path(name), set.to_bytes()).unwrap();
        self.slip(&["check", "--plan", plan, "--round", "1", "--edits", name, "--store", "store"])
    }
}

#[derive(Debug)]
struct Out {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl Out {
    fn code(&self) -> Option<i32> {
        self.status.code()
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.stdout.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
    }

    fn id(&self, key: &str) -> String {
        let v = self.value(key).unwrap_or_else(|| panic!("no `{key}` line: {self:?}"));
        v.split(':').next().unwrap().to_owned()
    }

    fn line(&self, prefix: &str) -> Option<&str> {
        self.stdout.lines().find(|l| l.starts_with(prefix))
    }

    fn has_line(&self, line: &str) -> bool {
        self.stdout.lines().any(|l| l == line)
    }
}

fn run_bounded(mut cmd: Command) -> Out {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("start slip");
    let stdout = reader(child.stdout.take().unwrap());
    let stderr = reader(child.stderr.take().unwrap());
    let status = wait_bounded(&mut child, BOUND);
    Out { status, stdout: stdout.join().unwrap(), stderr: stderr.join().unwrap() }
}

fn reader(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = r.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn wait_bounded(child: &mut Child, bound: Duration) -> ExitStatus {
    let deadline = Instant::now() + bound;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("slip did not finish within {bound:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Five observers: `a.cpp` defines `f`, `b.cpp` calls it, both through
/// `h.h`; `c.cpp`, `d.cpp` and `e.cpp` are given, and include `h.h` only if
/// their text does.
fn five(name: &str, header: &str, c: &str, d: &str, e: &str) -> Tree {
    let t = Tree::new(name);
    t.write("src/h.h", header);
    t.write("src/a.cpp", "#include \"h.h\"\nint f(int x) { return x + 1; }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
    t.write("src/c.cpp", c);
    t.write("src/d.cpp", d);
    t.write("src/e.cpp", e);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp", "src/e.cpp"]);
    t
}

const HEADER: &str = "#pragma once\nint f(int);\n";
const UNRELATED_C: &str = "int c() { return 3; }\n";
const UNRELATED_D: &str = "int d() { return 4; }\n";
const UNRELATED_E: &str = "int e() { return 5; }\n";

// Right twin (§5.5 Rule U): a rename whose header two of five observers
// include. The other three read no overlay file and no rule matches a key
// of theirs: `unchanged` (each had its job), and the run is verified.
#[test]
fn rule_u_right_twin_three_observers_are_unchanged() {
    let t = five("right", HEADER, UNRELATED_C, UNRELATED_D, UNRELATED_E);
    let plan = t.plan();
    let out = t.rename(&plan);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.line("declared ").is_some_and(|l| l.ends_with(": rules 1, exempt 0")), "{out:?}");
    assert_eq!(
        out.line("verify: "),
        Some(
            "verify: verified 2, unchanged 3, mismatch 0, not_parsed 0, unverifiable 0, \
             never_parsed 0, failed 0"
        ),
        "{out:?}"
    );
    assert!(out.has_line("identical: unchanged 3, rule matched 0, walks differ 0"), "{out:?}");
    assert!(out.has_line("agreement: stale 0, unused rules 0"), "{out:?}");
    assert!(out.has_line("state verified"), "{out:?}");
    assert!(!out.stderr.contains("slip: failed"), "{out:?}");
}

// Wrong twin (M-U1): one of the three declares `f` itself, with no include.
// The set given to `check` leaves it out, so its image is identical: Rule
// U makes it `unchanged`, and its job's `rule_use` (`direct` 1, no `via`)
// makes it stale. The run is not verified, and the `stale` line names it.
// Skipping the job, or not folding its `rule_use`, would verify this run.
#[test]
fn rule_u_wrong_twin_an_identical_image_that_keeps_the_old_name_is_stale() {
    let c = "extern int f(int);\nint c() { return f(3); }\n";
    let t = five("wrong", HEADER, c, UNRELATED_D, UNRELATED_E);
    let plan = t.plan();
    let out = t.rename(&plan);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let mut set = t.edit_set(&out.id("edits"));
    let ci = t.file_of(&set, "src/c.cpp").expect("the rename edits c.cpp");
    set.edits.retain(|e| e.file != ci);
    set.files.remove(ci as usize);
    for e in &mut set.edits {
        if e.file > ci {
            e.file -= 1;
        }
        assert!(e.pieces.iter().all(|p| !matches!(p, Piece::Copy(_))));
    }
    let out = t.check(&plan, &set, "less.edts");
    // The refusal first: what a mutant that loses the stale pair breaks.
    assert!(out.has_line("state not_verified"), "{out:?}");
    assert!(out.has_line("agreement: stale 1, unused rules 0"), "{out:?}");
    let suffix =
        format!(": still declared under its old name in {}", t.path("src/c.cpp").display());
    assert!(
        out.stdout.lines().any(|l| l.starts_with("stale ") && l.ends_with(&suffix)),
        "{suffix}: {out:?}"
    );
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(
        out.line("verify: "),
        Some(
            "verify: verified 2, unchanged 3, mismatch 0, not_parsed 0, unverifiable 0, \
             never_parsed 0, failed 0"
        ),
        "{out:?}"
    );
    assert!(out.has_line("identical: unchanged 3, rule matched 0, walks differ 0"), "{out:?}");
}

// M-U4 end to end (round 1 of review): `c.cpp` reads no overlay file, so
// its image is identical by identity, but it changed on disk after the map
// phase (no edit touches it). Its job does not compare (`unverifiable`), so
// Rule U does not apply: it keeps that state, its walks are not compared,
// and the run is incomplete, not verified.
#[test]
fn rule_u_an_identical_observer_whose_job_did_not_compare_keeps_its_state() {
    let t = five("drift", HEADER, UNRELATED_C, UNRELATED_D, UNRELATED_E);
    let plan = t.plan();
    let out = t.rename(&plan);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let set = t.edit_set(&out.id("edits"));
    t.write("src/c.cpp", "int c() { return 7; }\n");
    let out = t.check(&plan, &set, "same.edts");
    assert!(out.has_line("state incomplete"), "{out:?}");
    assert_eq!(
        out.line("verify: "),
        Some(
            "verify: verified 2, unchanged 2, mismatch 0, not_parsed 0, unverifiable 1, \
             never_parsed 0, failed 0"
        ),
        "{out:?}"
    );
    assert!(out.has_line("identical: unchanged 2, rule matched 0, walks differ 0"), "{out:?}");
}

/// The third twin's tree: `f` is inline in the header, and `c.cpp`, which
/// does not include it, defines an owned inline `renamed` of its own.
fn third_twin(name: &str) -> Tree {
    let c = "inline int renamed(int x) { return x * 2; }\nint c() { return renamed(1); }\n";
    let t = Tree::new(name);
    t.write("src/h.h", "#pragma once\ninline int f(int x) { return x + 1; }\n");
    t.write("src/a.cpp", "#include \"h.h\"\nint a() { return f(1); }\n");
    t.write("src/b.cpp", "#include \"h.h\"\nint g() { return f(2); }\n");
    t.write("src/c.cpp", c);
    t.write("src/d.cpp", UNRELATED_D);
    t.write("src/e.cpp", UNRELATED_E);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp", "src/e.cpp"]);
    t
}

/// The third twin's lines: `c.cpp` is identical and a rule matched a key
/// of it (its own `renamed` takes the key `f` under the rule: `via` 1,
/// `direct` 0, not stale). Its comparison stands: `mismatch`.
fn assert_third_twin_refused(out: &Out) {
    assert_eq!(out.code(), Some(1), "{out:?}");
    assert_eq!(
        out.line("verify: "),
        Some(
            "verify: verified 2, unchanged 2, mismatch 1, not_parsed 0, unverifiable 0, \
             never_parsed 0, failed 0"
        ),
        "{out:?}"
    );
    assert!(out.has_line("identical: unchanged 2, rule matched 1, walks differ 0"), "{out:?}");
    assert!(out.has_line("agreement: stale 0, unused rules 0"), "{out:?}");
    assert!(out.has_line("state not_verified"), "{out:?}");
}

// Third twin (M-U5, `spec/verify.md` §5.5 "Why `via` must be 0"): after the
// rename the program has two different inline definitions of
// `renamed(int)`, and `c()` may return 3. `c.cpp` is byte-identical, and
// not stale; only its comparison sees the change. Refused through `slip
// rename`, and through `slip check --edits` with the same edit set.
#[test]
fn rule_u_third_twin_an_identical_image_that_already_has_the_new_name_is_refused() {
    let t = third_twin("third");
    let plan = t.plan();
    let out = t.rename(&plan);
    assert_third_twin_refused(&out);
    let set = t.edit_set(&out.id("edits"));
    assert_eq!(set.state, SetState::Accepted, "{out:?}");
    assert!(t.file_of(&set, "src/c.cpp").is_none(), "c.cpp is not edited: {out:?}");
    assert_third_twin_refused(&t.check(&plan, &set, "same.edts"));
}

/// `d.cpp` includes the header under another name, `other.h`, a symbolic
/// link to it, and calls nothing.
fn symbolic_link(name: &str) -> Out {
    let d = "#include \"other.h\"\nint d() { return 4; }\n";
    let t = five(name, HEADER, UNRELATED_C, d, UNRELATED_E);
    std::os::unix::fs::symlink(t.path("src/h.h"), t.path("src/other.h")).unwrap();
    let plan = t.plan();
    t.rename(&plan)
}

// M-U3 (`spec/edits.md` §8.2: identity, not path): `d.cpp` reads `k.h`
// through a hard link, `other.h`, and the set given to `check` adds an edit
// of `k.h` to the rename's. `d.cpp`'s map shard names only `other.h`, never
// a path of the overlay: its image is not identical by identity, and it is
// not `unchanged` (its job says the file is another name of the
// overlay's: `unverifiable`).
#[test]
fn rule_u_a_hard_link_to_an_overlay_file_is_not_identical() {
    let k = "#pragma once\ninline int k() { return 1; }\n";
    let d = "#include \"other.h\"\nint d() { return k(); }\n";
    let t = five("hard-link", HEADER, UNRELATED_C, d, UNRELATED_E);
    t.write("src/k.h", k);
    std::fs::hard_link(t.path("src/k.h"), t.path("src/other.h")).unwrap();
    let plan = t.plan();
    let out = t.rename(&plan);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.has_line("identical: unchanged 3, rule matched 0, walks differ 0"), "{out:?}");
    let mut set = t.edit_set(&out.id("edits"));
    assert!(t.file_of(&set, "src/k.h").is_none() && t.file_of(&set, "src/other.h").is_none());
    // The edits by path, so that their file indices survive the new file.
    let paths: Vec<Vec<u8>> =
        set.edits.iter().map(|e| set.files[e.file as usize].path.clone()).collect();
    let mut kf = set.files[0].clone();
    kf.path = t.path("src/k.h").to_str().unwrap().as_bytes().to_vec();
    kf.size = k.len() as u64;
    kf.content = slip_model::hash::content_digest(k.as_bytes());
    set.files.push(kf);
    set.files.sort_by(|a, b| a.path.cmp(&b.path));
    for (e, p) in set.edits.iter_mut().zip(&paths) {
        e.file = set.files.iter().position(|f| f.path == *p).unwrap() as u64;
    }
    let mut extra = set.edits[0].clone();
    let at = k.find("return 1").unwrap() as u64 + 7;
    extra.file = t.file_of(&set, "src/k.h").unwrap();
    extra.lo = at;
    extra.hi = at + 1;
    extra.pieces = vec![Piece::Literal(b"2".to_vec())];
    set.edits.push(extra);
    set.edits.sort_by_key(|e| (e.file, e.lo));
    let out = t.check(&plan, &set, "linked.edts");
    assert!(out.has_line("identical: unchanged 2, rule matched 0, walks differ 0"), "{out:?}");
    assert!(out.line("verify: ").is_some_and(|l| l.contains(", unchanged 2, ")), "{out:?}");
    assert!(out.stderr.contains("other.h is another name of the overlay's "), "{out:?}");
    assert!(!out.has_line("state verified"), "{out:?}");
}

// A symbolic link to an overlay file (the identity is found with links
// followed, and the front end reads the file by its real path): `d.cpp`
// read the overlay's `h.h`, and is not `unchanged`.
#[test]
fn rule_u_a_symbolic_link_to_an_overlay_file_is_not_identical() {
    let out = symbolic_link("symlink");
    assert!(out.has_line("identical: unchanged 2, rule matched 0, walks differ 0"), "{out:?}");
    assert!(out.line("verify: ").is_some_and(|l| l.contains(", unchanged 2, ")), "{out:?}");
}

/// `resource/examples/<file>` of the repository.
fn example(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource/examples").join(file)
}

// Rule U on a script transform's run (`map --transform`, `reduce`,
// `check`): `rename_member.cpp` over a header two of five observers
// include. The three others are `unchanged`, and the run is verified.
#[test]
fn rule_u_script_transform_right_twin() {
    let t = Tree::new("script");
    t.write(
        "src/lib.h",
        "#pragma once\nnamespace lib {\nstruct widget {\n  int old_name(int) const;\n};\n}\n",
    );
    t.write(
        "src/a.cpp",
        "#include \"lib.h\"\nint lib::widget::old_name(int x) const { return x; }\n",
    );
    t.write(
        "src/b.cpp",
        "#include \"lib.h\"\nint ub(const lib::widget& w) { return w.old_name(1); }\n",
    );
    t.write("src/c.cpp", UNRELATED_C);
    t.write("src/d.cpp", UNRELATED_D);
    t.write("src/e.cpp", UNRELATED_E);
    t.db(&["src/a.cpp", "src/b.cpp", "src/c.cpp", "src/d.cpp", "src/e.cpp"]);
    let plan = t.plan();
    let transform = example("rename_member.cpp");
    let map = t.slip(&[
        "map",
        "--plan",
        &plan,
        "--transform",
        transform.to_str().unwrap(),
        "--owned",
        "src",
        "--store",
        "store",
        "-j",
        "1",
        "--transform-arg",
        "-DRENAME_FROM=\"lib::widget::old_name\"",
        "--transform-arg",
        "-DRENAME_TO=\"new_name\"",
    ]);
    assert_eq!(map.code(), Some(0), "{map:?}");
    let reduce = t.slip(&["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    let edits = reduce.id("edits");
    let check =
        t.slip(&["check", "--plan", &plan, "--round", "1", "--edits", &edits, "--store", "store"]);
    assert_eq!(check.code(), Some(0), "{check:?}");
    assert_eq!(
        check.line("verify: "),
        Some(
            "verify: verified 2, unchanged 3, mismatch 0, not_parsed 0, unverifiable 0, \
             never_parsed 0, failed 0"
        ),
        "{check:?}"
    );
    assert!(check.has_line("identical: unchanged 3, rule matched 0, walks differ 0"), "{check:?}");
    assert!(check.has_line("state verified"), "{check:?}");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
