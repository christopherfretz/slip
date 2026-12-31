//! WP-942. `--judged-control` searches one plan. It publishes an image of which
//! every reader is accepted, or it stops with `conflicts` and writes nothing.
//! With `--back-out` units stay after a rejection, as before
//! (`spec/landed/migrate/WP-942.md`).
use super::emitted_images::failing;
use super::one_pass::{ONE_PASS, by_compiler};
use super::wp438_judge::{run_text, run_to_end};
use super::wp463_ladders::rows;
use super::wp636_stays::control;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const BACK_OUT: &[&str] = &["--judged-control", "--back-out"];
const OLD_TO_NEU: [&str; 4] = ["--from", "old", "--to", "neu"];
/// The parts of the readers, in the order of [`Ended::readers`].
const PARTS: [&str; 4] = [
    "decided_by_records",
    "decided_by_compiler_equal_rows",
    "decided_by_compiler_differing_rows",
    "not_decided",
];

type Files<'a> = &'a [(&'a str, &'a str)];

struct Ended {
    at: String,
    root: PathBuf,
    /// Keeps the directory.
    _scratch: case_scratch::Scratch,
    code: i32,
    /// The standard output.
    out: String,
    summary: Value,
}

/// The first of `files` is the program `m.cpp`. The run can write to a patch and
/// to an overlay, which an earlier run has left behind.
fn run(
    tag: &str,
    standard: &str,
    files: Files<'_>,
    policy: &str,
    rounds: &str,
    options: &[&str],
) -> Ended {
    let at = format!("wp942-{tag}-{standard}");
    let scratch = test_root(&at);
    let root = scratch.to_path_buf();
    let (main, extra) = files.split_first().unwrap();
    for left in ["final.patch", "vfs.json"] {
        fs::write(root.join(left), "of an earlier run\n").unwrap();
    }
    let (code, _, summary) =
        run_to_end(&root, rounds, main.1, policy, extra, (options, standard), |_| {});
    let out = fs::read_to_string(root.join("stdout")).unwrap();
    let ended = Ended { at, root, _scratch: scratch, code, out, summary };
    for (path, text) in files {
        let now = fs::read_to_string(ended.root.join("src").join(path)).unwrap();
        assert_eq!(now, *text, "{}: the run wrote {path}", ended.at);
    }
    ended
}

impl Ended {
    fn word(&self, name: &str) -> &str {
        get_str(&self.summary, name).unwrap()
    }

    fn patch(&self) -> Option<String> {
        fs::read_to_string(self.root.join("final.patch")).ok()
    }

    fn readers(&self) -> [u64; 4] {
        PARTS.map(|part| get_u64(&self.summary, part).unwrap())
    }

    /// [`Self::published_by`] with the digest as the judge, which finds all `readers` equal,
    /// and the records decide each of them too.
    fn published(&self, line: &str, state: &str, readers: u64) {
        let line = by_digest(line, readers, readers);
        self.published_by(
            &line,
            state,
            [readers, 0, 0, 0],
            &format!("{readers} decided_by_digest, 0 decided_by_digest_over_records"),
        );
    }

    /// Published with the first line `line`, the `plan_state` `state`, and the
    /// readers `readers`, each accepted. The line that counts them ends with `digest`.
    fn published_by(&self, line: &str, state: &str, readers: [u64; 4], digest: &str) {
        assert_eq!((self.code, self.word("stop_reason")), (0, "refusal_free"), "{self}");
        assert_eq!(self.word("plan_state"), state, "{self}");
        assert_eq!(self.out.lines().next(), Some(line), "{self}");
        assert!(self.patch().is_some_and(|patch| patch.contains("+++ ")), "{self}");
        assert_eq!((self.readers(), readers[3]), (readers, 0), "{self}");
        let [a, b, c, d] = readers;
        let said = format!(
            "{} reader(s): {a} decided_by_records, {b} decided_by_compiler_equal_rows, \
             {c} decided_by_compiler_differing_rows, {d} not_decided{}{digest}",
            a + b + c + d,
            if digest.is_empty() { "" } else { ", " }
        );
        assert!(self.out.lines().any(|line| line == said), "no {said:?}: {self}");
    }

    /// The image is accepted and changes no file. The first line counts no digest for a reader
    /// that reads no changed file.
    fn unchanged(&self, line: &str, state: &str) {
        let line = by_digest(line, 1, 0);
        assert_eq!((self.code, self.word("stop_reason")), (0, "base_verified"), "{self}");
        assert_eq!(self.word("plan_state"), state, "{self}");
        assert_eq!(self.out.lines().next(), Some(&*line), "{self}");
        assert_eq!(self.patch().as_deref(), Some(""), "{self}");
    }

    /// Nothing is published and no file is written. `judged` is the end of the
    /// search, and `refused` the main files of the readers that it lists.
    fn conflicts(&self, judged: &str, refused: &[&str], readers: [u64; 4]) {
        assert_eq!((self.code, self.word("stop_reason")), (1, "conflicts"), "{self}");
        assert_eq!(self.word("plan_state"), "conflicts", "{self}");
        for file in ["final.patch", "vfs.json"] {
            assert!(!self.root.join(file).exists(), "{file}: {self}");
        }
        assert_eq!(self.summary.get("overlay"), Some(&Value::Null), "{self}");
        assert!(rows(&self.summary, "changed_files").is_empty(), "{self}");
        assert!(rows(self.summary.get("sides").unwrap(), "movers").is_empty(), "{self}");
        let control = control(&self.summary);
        assert_eq!(get_str(control, "stop"), Some(judged), "{self}");
        assert!(rows(control, "stays").is_empty(), "{self}");
        let listed = rows(control.get("unpublished").unwrap(), "readers").iter();
        let mut mains: Vec<_> =
            listed.map(|r| get_str(r, "main").unwrap().rsplit_once('/').unwrap().1).collect();
        mains.sort_unstable();
        assert_eq!(mains, refused, "{self}");
        assert_eq!(self.readers(), readers, "{self}");
        assert!(!self.out.contains("moved "), "{self}");
        let last = format!(
            "conflicts: nothing is published; the causes are in \
             `rounds[0].site_ladders.judged_control.unpublished` of {}",
            self.root.join("summary.json").display()
        );
        assert_eq!(self.out.lines().last(), Some(&*last), "{self}");
    }
}

impl std::fmt::Display for Ended {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} exit {}\n{}\n{:?}", self.at, self.code, self.out, self.summary)
    }
}

/// The first line of a run without a compiler: the front end alone reads `readers`, and the
/// digest is equal for `equal` of them.
fn by_digest(line: &str, readers: u64, equal: u64) -> String {
    format!(
        "{line}; {readers} reader(s) accepted on the front end's reading alone; the command's \
         compiler was not asked; decided by the outcome digest: {equal} equal, 0 equal_in_core, \
         0 refused_over_records, 0 records_accept_digest_unknown"
    )
}

fn with<'a>(options: &[&'a str]) -> Vec<&'a str> {
    [options, &OLD_TO_NEU].concat()
}

#[test]
fn wp942_all_moves() {
    let main = "namespace old { int f(); } int g() { return old::f(); }\n";
    let defined = "namespace old { int f() { return 7; } }\n";
    for standard in STANDARDS {
        let files = [("m.cpp", main), ("f.cpp", defined)];
        let ended = run("all", standard, &files, "", "40", &with(ONE_PASS));
        ended.published("moved 1/1, declared stays 0, waived 0", "complete", 2);
        // No reader defines the function. Then it stays for a rule of the plan, and
        // no line of the policy file says so.
        let ended = run("undefined", standard, &files[..1], "", "40", &with(ONE_PASS));
        ended.unchanged("moved 0/1, declared stays 0, waived 0", "partial");
        let policy = "moves old::f()\n";
        let ended = run("moves", standard, &files[..1], policy, "40", &with(ONE_PASS));
        ended.published("moved 1/1, declared stays 0, waived 0", "complete", 1);
    }
}

/// Two types of one name: the owned `T` moves to where the read-only one is.
const OWNED: (&str, &str) = ("own.h", "#pragma once\nnamespace old { struct T {}; }\n");
const TAKEN: (&str, &str) = ("dep/taken.h", "#pragma once\nnamespace neu { struct T {}; }\n");
const BOTH: &str = "#include \"own.h\"\n#include \"dep/taken.h\"\nold::T a; neu::T b;\n";

#[test]
fn wp942_a_taken_name_publishes_nothing() {
    for standard in STANDARDS {
        let files = [("m.cpp", BOTH), OWNED, TAKEN];
        let ended = run("taken", standard, &files, "", "40", &with(ONE_PASS));
        ended.conflicts("rejected", &["m.cpp"], [0, 0, 0, 1]);
        // The type stays, so nothing is left to write.
        let before = run("taken-back-out", standard, &files, "", "40", &with(BACK_OUT));
        assert_eq!((before.code, before.word("stop_reason")), (0, "base_verified"), "{before}");
        assert_eq!(before.word("plan_state"), "complete", "{before}");
        assert_eq!(rows(control(&before.summary), "stays").len(), 1, "{before}");
        assert_eq!(before.patch().as_deref(), Some(""), "{before}");
    }
}

/// The policy file says that the type stays, and what else is owned moves.
#[test]
fn wp942_a_declared_stay_is_published() {
    let main = format!(
        "{BOTH}namespace old {{ int f() {{ return 7; }} }}\nint g() {{ return old::f(); }}\n"
    );
    for standard in STANDARDS {
        for (tag, main, line) in [
            ("declared", BOTH, "moved 0/1, declared stays 1, waived 0"),
            ("declared-beside", &main, "moved 1/2, declared stays 1, waived 0"),
        ] {
            let files = [("m.cpp", main), OWNED, TAKEN];
            let ended = run(tag, standard, &files, "stay old::T\n", "40", &with(ONE_PASS));
            if tag == "declared-beside" {
                ended.published(line, "declared_partial", 1);
            } else {
                ended.unchanged(line, "declared_partial");
            }
        }
    }
}

/// `acme::` is ambiguous at the call of the first image. One step of the search
/// writes `::acme::`, and that image is published.
const REPAIRED: &str = "namespace legacy { int k(){return 7;} }
namespace other { namespace acme { int k(); } }
using namespace other;
int g(){return legacy::k();}
";

#[test]
fn wp942_a_step_that_repairs_the_reader_is_published() {
    for standard in STANDARDS {
        let ended = run("step", standard, &[("m.cpp", REPAIRED)], "", "40", ONE_PASS);
        ended.published("moved 1/1, declared stays 0, waived 0", "complete", 1);
        assert_eq!(get_u64(control(&ended.summary), "judgments"), Some(2), "{ended}");
        assert!(ended.patch().unwrap().contains("+int g(){return ::acme::k();}"), "{ended}");
    }
}

/// The search has no judgment left for the step.
#[test]
fn wp942_a_spent_budget_publishes_nothing() {
    for standard in STANDARDS {
        let ended = run("budget", standard, &[("m.cpp", REPAIRED)], "", "1", ONE_PASS);
        ended.conflicts("budget_exhausted", &["m.cpp"], [0, 0, 0, 1]);
    }
}

#[test]
fn wp942_two_taken_names_in_two_readers_publish_nothing() {
    let other = "#include \"dep/more.h\"\nnamespace old { struct U {}; }\nold::U c; neu::U d;\n";
    let more = "#pragma once\nnamespace neu { struct U {}; }\n";
    for standard in STANDARDS {
        let files = [("m.cpp", BOTH), OWNED, TAKEN, ("b.cpp", other), ("dep/more.h", more)];
        let ended = run("two", standard, &files, "", "40", &with(ONE_PASS));
        ended.conflicts("rejected", &["b.cpp", "m.cpp"], [0, 0, 0, 2]);
    }
}

/// The readers that are accepted do not get their part of the image.
#[test]
fn wp942_one_refused_reader_beside_three_accepted_ones_publishes_nothing() {
    let unit = |n: u32| {
        format!(
            "namespace old {{ int f{n}() {{ return {n}; }} }}\nint g{n}() {{ return old::f{n}(); }}\n"
        )
    };
    let [a, b, c] = [1, 2, 3].map(unit);
    for standard in STANDARDS {
        let files = [("m.cpp", BOTH), OWNED, TAKEN, ("a.cpp", &a), ("b.cpp", &b), ("c.cpp", &c)];
        let ended = run("beside", standard, &files, "", "40", &with(ONE_PASS));
        ended.conflicts("rejected", &["m.cpp"], [3, 0, 0, 1]);
    }
}

/// A run of this command never edits the sources, so it does not know `--write`.
#[test]
fn wp942_the_sources_are_never_written() {
    let main = "namespace old { int f(); }\n";
    let root = test_root("wp942-write");
    let options = [&with(ONE_PASS)[..], &["--write"]].concat();
    let (code, said) = run_text(&root, "40", main, "", &[], (&options, "c++23"), |_| {});
    assert_eq!(code, 2, "{said}");
    assert_eq!(fs::read_to_string(root.join("src/m.cpp")).unwrap(), main);
    assert!(!root.join("final.patch").exists() && !root.join("summary.json").exists(), "{said}");
}

/// One reader for each judge. In `m.cpp` the records decide all. In `b.cpp` verify
/// leaves one row that is equal in both images. In `c.cpp` a pattern finds one more
/// function in the image, so its row differs, and the compiled code is equal.
#[test]
fn wp942_each_reader_counts_for_the_judge_that_accepted_it() {
    // The compiler is what the test is about: see WP-1064.
    let _judge = by_compiler();
    let equal = "#pragma once\nstruct Q { int v = 1; };\n\
                 template <class T> int gone(T *p) { return (p->Q::~Q(), 7); }\n\
                 static_assert([] { return 4; }() == 4);\n";
    let uses_equal = "#include \"dep/equal.h\"\nnamespace legacy { int b() { return 0; } }\n\
                      int other() { Q q; return gone(&q) + legacy::b(); }\n";
    let os = "#pragma once\nnamespace acme { struct OS { int n = 0; \
              OS &operator<<(int v) { n += v; return *this; } }; }\n";
    let put = "#pragma once\n#include \"dep/os.h\"\nnamespace acme { template <class S, class T> \
               S &&put(S &&s, const T &v) { s << v; return static_cast<S &&>(s); } }\n";
    let uses_differing = "#include \"dep/os.h\"\n\
         namespace legacy { enum Kind { A }; acme::OS &operator<<(acme::OS &, Kind); }\n\
         #include \"dep/put.h\"\n\
         acme::OS &legacy::operator<<(acme::OS &o, legacy::Kind) { return o << 5; }\n\
         int use() { acme::OS o; acme::put(o, 1); o << legacy::A; return o.n; }\n";
    let main = "namespace legacy { int m() { return 0; } }\nint main() { return legacy::m(); }\n";
    for standard in STANDARDS {
        let files = [
            ("m.cpp", main),
            ("b.cpp", uses_equal),
            ("c.cpp", uses_differing),
            ("dep/equal.h", equal),
            ("dep/os.h", os),
            ("dep/put.h", put),
        ];
        let ended = run("counts", standard, &files, "", "40", ONE_PASS);
        ended.published_by("moved 4/4, declared stays 0, waived 0", "complete", [1, 1, 1, 0], "");
    }
}

/// `--publish-unconfirmed` publishes a reader that the comparison refuses. That is no
/// decision, so the reader is in the last count.
#[test]
fn wp942_a_released_reader_is_not_decided() {
    // The compiler is what the test is about: see WP-1064.
    let _judge = by_compiler();
    let main = "namespace old { int f() { return 7; } }\nint main() { return old::f(); }\n";
    for standard in STANDARDS {
        let at = format!("wp942-released-{standard}");
        let scratch = test_root(&at);
        let root = scratch.to_path_buf();
        let real = oracle::oracle().as_command_word().to_string_lossy().into_owned();
        let compiler = format!("--compiler={real}={}", failing(&root).display());
        let released = format!("--publish-unconfirmed={}", root.join("src/m.cpp").display());
        for (released, stop, readers) in [
            (None, (1, "conflicts"), [0, 0, 0, 1]),
            (Some(&*released), (5, "refusal_free"), [0, 0, 0, 1]),
        ] {
            let mut options = with(ONE_PASS);
            options.push(&compiler);
            options.extend(released);
            let (code, _, summary) =
                run_to_end(&root, "40", main, "", &[], (&options, standard), |_| {});
            assert_eq!(
                (code, get_str(&summary, "stop_reason").unwrap()),
                stop,
                "{at}: {summary:?}"
            );
            let counts = PARTS.map(|part| get_u64(&summary, part).unwrap());
            assert_eq!(counts, readers, "{at}: {summary:?}");
        }
    }
}
