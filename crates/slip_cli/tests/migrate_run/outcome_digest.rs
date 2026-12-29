//! WP-953, `spec/landed/migrate/WP-953.md`: `--outcome-digest`. The front end's
//! digest of what a reader resolves to decides it before its compiler does.
use super::emitted_images::{ABSENT, Compiler, Ran, clang, failing};
use super::emitted_rows::clang_for_images;
use super::equal_undecided::{Case, NOT_CLOSED, VALUES, asking, moved};
use super::wp463_ladders::rows;
use super::*;

const JUDGED: [&str; 2] = ["--judged-control", "--closed-world"];
const FIRST: [&str; 2] = ["--outcome-digest", "first"];
const ONLY: [&str; 2] = ["--outcome-digest", "only"];
const CROSS: &str = "--cross-check-compiled";
/// Not an option: [`run_by`] leaves `--closed-world` out.
const OPEN_WORLD: &str = "open world";
const STANDARD: &str = "c++20";
/// A function that moves and one that calls it.
const CALL: &str = "namespace legacy { inline int g() { return 7; } }
int main() { return legacy::g() - 7; }\n";
/// The same with a class, which this front end digests in no unit.
const CLASS: &str = "namespace legacy { struct S { int v; }; inline int g() { return 7; } }
int main() { legacy::S s{0}; return legacy::g() - 7 + s.v; }\n";

struct Ended {
    code: i32,
    ran: Ran,
    out: String,
    conflicts: Option<Value>,
    /// The directory of the compiler.
    tools: case_scratch::Scratch,
}

/// A run whose command names a compiler that is not there; `compiler` makes the
/// program that is called for it.
fn run_by(
    tag: &str,
    case: &Case,
    compiler: impl FnOnce(&Path) -> String,
    options: &[&str],
) -> Ended {
    let tools = test_root(&format!("wp953-tools-{tag}"));
    let absent = Compiler { path: ABSENT.into(), ..clang() };
    let instead = format!("{ABSENT}={}", compiler(&tools));
    let rounds = tools.join("rounds");
    let own = ["--compiler", &instead, "--rounds-dir", rounds.to_str().unwrap()];
    let judged = if options.contains(&OPEN_WORLD) { &JUDGED[..1] } else { &JUDGED[..] };
    let options = options.iter().copied().filter(|option| *option != OPEN_WORLD);
    let options: Vec<_> = judged.iter().copied().chain(own).chain(options).collect();
    let (code, _, ran) = case.run_beside(&absent, STANDARD, &options, "\"-c\"", &[]);
    let out = fs::read_to_string(ran.root.join("stdout")).unwrap();
    let conflicts = fs::read(rounds.join("conflicts.json")).ok();
    let conflicts = conflicts.map(|list| json::parse(&list).unwrap());
    Ended { code, ran, out, conflicts, tools }
}

/// [`run_by`] a compiler that compiles nothing.
fn without_a_compiler(tag: &str, case: &Case, options: &[&str]) -> Ended {
    run_by(tag, case, |tools| failing(tools).display().to_string(), options)
}

fn program(tag: &str, main: &str) -> Case {
    Case::new(&format!("wp953-{tag}"), &[("m.cpp", main)])
}

impl Ended {
    fn count(&self, key: &str) -> Option<u64> {
        get_u64(&self.ran.summary, key)
    }

    /// The readers that the records call `records` and the digest `digest`.
    fn table(&self, records: &str, digest: &str) -> u64 {
        let table = get_field(&self.ran.summary, "digest_table").unwrap();
        get_u64(get_field(table, records).unwrap(), digest).unwrap()
    }

    fn published(&self) {
        assert_eq!(self.code, 0, "{}: {}", self.ran.at, self.out);
        moved(&self.ran, &clang(), STANDARD, [0, 0]);
        assert!(self.conflicts.is_none(), "{}", self.ran.at);
    }

    /// Nothing is published. The result is the only item of the list.
    fn refused(&self) -> &Value {
        assert_eq!((self.code, &*self.ran.patch), (1, ""), "{}: {}", self.ran.at, self.out);
        let [item] = rows(self.conflicts.as_ref().unwrap(), "items") else {
            panic!("{}: {:?}", self.ran.at, self.conflicts)
        };
        item
    }

    fn reasons(&self) -> Vec<&str> {
        let reasons = rows(&self.ran.summary, "digest_unknown_reasons").iter();
        reasons.map(|of| get_str(of, "reason").unwrap()).collect()
    }
}

/// Class and kind.
fn what(item: &Value) -> [&str; 2] {
    ["class", "kind"].map(|key| get_str(item, key).unwrap())
}

/// The reader is accepted by its digest. No compiler can run, and without the
/// option the same run publishes nothing.
#[test]
fn wp953_an_equal_digest_needs_no_compiler() {
    let case = program("call", CALL);
    for option in [FIRST, ONLY] {
        let ended = without_a_compiler("call", &case, &option);
        ended.published();
        let decided = ["decided_by_digest", "decided_by_records", "not_decided"];
        let decided = decided.map(|key| ended.count(key));
        assert_eq!(decided, [Some(1), Some(1), Some(0)], "{}", ended.ran.at);
        assert_eq!(ended.table("accepted", "equal"), 1);
        let line = "accepted by records, digest different: 0 reader(s)";
        assert!(ended.out.lines().any(|l| l == line), "{}", ended.out);
    }
    let without = without_a_compiler("call-off", &case, &[]);
    assert_eq!(what(without.refused()), ["proof", "compiled"]);
}

/// Without the option, and with `off`, nothing says a word of a digest.
#[test]
fn wp953_off_writes_nothing_of_a_digest() {
    let runs = [("off", &["--outcome-digest", "off"][..]), ("none", &[])].map(|(tag, options)| {
        let clang = |_: &Path| clang().path.display().to_string();
        let ended = run_by(tag, &program("off", CALL), clang, options);
        ended.published();
        assert!(!ended.out.contains("digest"), "{}", ended.out);
        assert!(!ended.out.contains("reading alone"), "{}", ended.out);
        let new = [
            "decided_by_digest",
            "digest_table",
            "digest_unknown_reasons",
            "digest_different",
            "digest_panics",
            "front_end_reading_only",
        ];
        assert!(!new.iter().any(|key| ended.ran.said.contains(key)), "{}", ended.ran.said);
        ended.ran.patch
    });
    assert_eq!(runs[0], runs[1]);
}

/// A stay that the policy declares is one in the digest too. As a mover it would
/// have the new name in the source alone, and the reader would go to its
/// compiler, which fails.
#[test]
fn wp953_a_declared_stay_is_a_stay_of_the_digest() {
    let main = "namespace legacy {
inline int g() { return 3; }
inline int stays() { return 4; }
}
int main() { return legacy::g() + legacy::stays() - 7; }\n";
    let case = Case::with_policy("wp953-stay", "stay legacy::stays()\n", &[("m.cpp", main)]);
    let ended = without_a_compiler("stay", &case, &FIRST);
    ended.published();
    assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
    assert!(ended.ran.patch.contains("acme::g()"), "{}", ended.ran.patch);
    assert!(!ended.ran.patch.contains("acme::stays()"), "{}", ended.ran.patch);
}

/// With `--cross-check-compiled` an equal digest does not hide what the compiler
/// says: other code, or that it fails, which is no word on the code.
#[test]
fn wp953_compiled_code_can_contradict_an_equal_digest() {
    let valued =
        format!("#ifndef VALUE\n#define VALUE 7\n#endif\n{}", CALL.replace("7; }", "VALUE; }"));
    let case = program("cross", &valued);
    let options = [&FIRST[..], &[CROSS]].concat();
    let agrees = run_by("agrees", &case, |_| clang().path.display().to_string(), &options);
    agrees.published();
    assert_eq!(agrees.count("decided_by_digest"), Some(1));
    assert_eq!(agrees.count("front_end_reading_only"), Some(0));
    assert!(!agrees.out.contains("reading alone"), "{}", agrees.out);
    let differs = run_by("differs", &case, |tools| clang_for_images(tools, "-DVALUE=8"), &options);
    let fails = without_a_compiler("fails", &case, &options);
    for (ended, kind, words) in [
        (differs, "digest_disagrees", "compiled code differs: the compiler emits something else"),
        (
            fails,
            "cross_check_failed",
            "and the compiler of the cross-check failed: source: does not compile: error: out of \
             luck",
        ),
    ] {
        let item = ended.refused();
        assert_eq!(what(item), ["proof", kind], "{item:?}");
        let message = get_str(item, "message").unwrap();
        let begin = format!("the outcome digest is equal, {words}");
        assert!(message.starts_with(&begin), "{message}");
        assert!(!ended.out.contains("--publish-unconfirmed"), "{}", ended.out);
        let [reader] = rows(&ended.ran.summary, "unconfirmed") else { panic!("{}", ended.out) };
        assert_eq!(get_str(reader, "release"), None, "{reader:?}");
    }
}

/// A program in `dir` with the version of Clang that notes each other call and fails.
fn never_called(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join("c++");
    let clang = clang().path.display().to_string();
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *--version*) exec {clang} \"$@\";; esac\n\
         echo \"$*\" >> {}\nexit 1\n",
        dir.join("calls").display()
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program.display().to_string()
}

/// `only` starts no compiler for any reader: one that the digest accepts, one that it
/// refuses, one that no change reaches. The accepted ones are counted.
#[test]
fn wp953_only_starts_no_compiler() {
    let other = "int other() { return 1; }\n";
    for (tag, main, reading_only) in [("accepts", CALL, Some(2)), ("refuses", CLASS, Some(1))] {
        let case = Case::new(&format!("wp953-{tag}"), &[("m.cpp", main), ("other.cpp", other)]);
        let ended = run_by(tag, &case, never_called, &ONLY);
        assert_eq!(ended.code, i32::from(tag == "refuses"), "{}", ended.out);
        let calls = fs::read_to_string(ended.tools.join("calls")).unwrap_or_default();
        assert_eq!(calls, "", "{tag}");
        assert_eq!(ended.count("front_end_reading_only"), reading_only, "{}", ended.out);
    }
}

/// Without `--closed-world` nothing accepts a reader that verify cannot decide. That is
/// what `only` says too, in the words of a run without a digest, and it does not call an
/// equal digest unknown.
#[test]
fn wp953_only_names_the_closed_world() {
    let main = format!("static_assert([] {{ return 4; }}() == 4);\n{CALL}");
    let case = program("world", &main);
    let clang = |_: &Path| clang().path.display().to_string();
    let [off, only] = [("world-off", &[][..]), ("world-only", &ONLY)].map(|(tag, digest)| {
        let ended = run_by(tag, &case, clang, &[digest, &[OPEN_WORLD]].concat());
        let list = json::write_pretty(ended.conflicts.as_ref().unwrap()).unwrap();
        assert!(!list.contains("digest_unknown"), "{list}");
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        let [reader] = rows(&ended.ran.summary, "unconfirmed") else { panic!("{}", ended.out) };
        let reader =
            ["reason", "now", "release"].map(|key| get_str(reader, key).map(str::to_owned));
        assert_eq!(reader[0].as_deref(), Some(NOT_CLOSED), "{tag}");
        reader
    });
    assert_eq!(off, only);
    // In a closed world the digest accepts the same reader.
    let closed = without_a_compiler("world-closed", &case, &ONLY);
    closed.published();
}

/// Verify has undecided rows of its own on a reader whose digest is different. They
/// stay in the list, and the digest is in an item beside them, with its rows: in a run
/// where it refuses the reader, and in one where the compiler does.
#[test]
fn wp953_the_digest_is_listed_beside_the_rows_of_verify() {
    let main = "#include \"dep/x.h\"
namespace legacy { template <class T> int h() { return sizeof(char[1u <= T(1) ? 1 : 2]); } }
namespace legacy { template <class T> constexpr bool operator<=(unsigned, T) { return false; } }
int main() { return legacy::h<acme::X>() - 1; }\n";
    let header = "#pragma once
namespace acme { struct X { constexpr explicit X(unsigned) {} };
constexpr bool operator<=(long, X) { return true; } }\n";
    let files = [("m.cpp", main), ("dep/x.h", header)];
    let case = Case::with_policy("wp953-beside", "stay legacy::h\n", &files);
    let clang = |_: &Path| clang().path.display().to_string();
    for (tag, how) in [("beside-only", ONLY), ("beside-first", FIRST)] {
        let ended = run_by(tag, &case, clang, &how);
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        let items = rows(ended.conflicts.as_ref().unwrap(), "items");
        let of_digest = |item: &&Value| what(item) == ["proof", "digest_different"];
        let (digest, others): (Vec<_>, Vec<_>) = items.iter().partition(of_digest);
        let [item] = digest[..] else { panic!("{tag}: {items:?}") };
        assert!(!others.is_empty(), "{tag}: {items:?}");
        let listed = rows(get_field(item, "evidence").unwrap(), "digest");
        assert!((1..=5).contains(&listed.len()), "{tag}: {listed:?}");
        let subject = |of: &&Value| get_str(of, "role") == Some("subject");
        assert!(rows(item, "entities").iter().any(|of| subject(&of)), "{tag}: {item:?}");
        let message = get_str(item, "message").unwrap();
        assert!(message.starts_with("the outcome digest is different: "), "{tag}: {message}");
    }
}

/// Verify has no verdict on a closure that a `static_assert` calls, and without the
/// option the compiler decides the reader. The digest does it without one.
#[test]
fn wp953_an_equal_digest_decides_what_verify_cannot() {
    let case = program("undecided", &format!("static_assert([] {{ return 4; }}() == 4);\n{CALL}"));
    for option in [FIRST, ONLY] {
        let ended = without_a_compiler("undecided", &case, &option);
        ended.published();
        assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
        assert_eq!(ended.table("undecided", "equal"), 1, "{}", ended.out);
    }
    let clang = |_: &Path| clang().path.display().to_string();
    let without = run_by("undecided-off", &case, clang, &[]);
    without.published();
    assert_eq!(without.count("decided_by_compiler_equal_rows"), Some(1), "{}", without.out);
}

/// The compiler of the command decides this reader without the option, for the
/// constant that a lambda asks for. The digest does not know the reader either, so
/// nothing changes: `first` asks the compiler, and `only` refuses.
#[test]
fn wp953_an_unknown_digest_accepts_nothing() {
    let rest = "int main() { char a[ASK]; return sizeof a + legacy::g(); }\n";
    let case = asking("wp953-unknown", "other", "int g() { return 0; }", VALUES, rest);
    let clang = |_: &Path| clang().path.display().to_string();
    let ended = run_by("unknown", &case, clang, &FIRST);
    let decided =
        ["decided_by_digest", "decided_by_compiler_equal_rows"].map(|key| ended.count(key));
    assert_eq!(decided, [Some(0), Some(1)], "{}: {}", ended.ran.at, ended.out);
    assert_eq!((ended.code, ended.table("undecided", "unknown")), (0, 1));
    assert!(!ended.reasons().is_empty());
    refused_for(&without_a_compiler("unknown-only", &case, &ONLY), "digest_unknown", "unknown");
}

fn refused_for(ended: &Ended, kind: &str, verdict: &str) {
    let item = ended.refused();
    assert_eq!(what(item), ["proof", kind], "{item:?}");
    let digest = rows(get_field(item, "evidence").unwrap(), "digest");
    assert!((1..=5).contains(&digest.len()), "{digest:?}");
    assert!(digest.iter().any(|row| get_str(row, "verdict") == Some(verdict)), "{digest:?}");
}

/// `only` accepts nothing on verify's word where the digest does not know.
#[test]
fn wp953_only_refuses_what_the_digest_does_not_know() {
    let case = program("class", CLASS);
    let ended = without_a_compiler("class", &case, &ONLY);
    refused_for(&ended, "digest_unknown", "unknown");
    assert_eq!(ended.reasons(), ["NotCovered(class)"]);
}

/// `main` is moved right, and the digest calls it different, for a row that the
/// source alone has: the run names the reader and its first row, which has `name`.
fn wrongly_different(tag: &str, main: &str, name: &str) {
    let case = program(tag, main);
    let clang = |_: &Path| clang().path.display().to_string();
    let first = run_by(tag, &case, clang, &FIRST);
    first.published();
    assert_eq!(first.table("accepted", "different"), 1);
    let line = first.out.lines().find(|l| l.starts_with("accepted by records, digest different"));
    let line = line.unwrap();
    assert!(line.contains(": 1 reader(s), first ") && line.contains(name), "{line}");
    refused_for(&run_by(tag, &case, clang, &ONLY), "digest_different", "removed");
}

/// A right image that the digest calls different.
const UNNAMED: &str =
    "namespace legacy { namespace { int h() { return 7; } } int g() { return h(); } }
int main() { return legacy::g() - 7; }\n";

/// The front end's move map cannot select an unnamed namespace, so its members
/// keep the old name in the source.
#[test]
fn known_wrong_wp953_a_member_of_an_unnamed_namespace_is_different() {
    wrongly_different("unnamed", UNNAMED, "::h()`");
}

/// The key of a function template has the expression in its return type, and a
/// function template that is called there by a qualified name keeps its old name in
/// the source. Without the qualifier, or for a function that is no template, the
/// two sides are equal.
#[test]
fn known_wrong_wp953_a_qualified_call_in_a_signature_is_different() {
    let main = "namespace legacy { namespace in { template <class T> int k(T) { return 7; } }
template <class T> auto f(T t) -> decltype(in::k(t)) { return in::k(t); } }
int main() { return legacy::f(0) - 7; }\n";
    // `main` differs for what it calls.
    wrongly_different("signature", main, "`main()` different");
    let equal = main.replace("decltype(in::k(t))", "int");
    let ended = without_a_compiler("signature-plain", &program("signature-plain", &equal), &FIRST);
    ended.published();
    assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
}

/// A reader that does not parse has no digest that is equal, also if no edit
/// reaches it. And `sizeof` of an expression, on which an earlier front end
/// panicked, ends the run with a verdict.
#[test]
fn wp953_an_error_is_never_equal_and_ends_no_run() {
    let main = "namespace legacy { inline int g(int a = 0) { return sizeof a + 3; } }
int main() { return legacy::g() - 7; }\n";
    let ended = without_a_compiler("sizeof", &program("sizeof", main), &FIRST);
    ended.published();
    assert_eq!(ended.count("decided_by_digest"), Some(1));
    let broken = format!("{CALL}int x = nope;\n");
    let ended = without_a_compiler("broken", &program("broken", &broken), &FIRST);
    assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
    assert_eq!(ended.count("decided_by_digest").unwrap_or(0), 0);
}

/// The case's command names a compiler that is not there, and the run allows that
/// it is not compiled.
fn not_compiled(tag: &str, case: &Case, options: &[&str]) -> Ended {
    let tools = test_root(&format!("wp971-tools-{tag}"));
    let absent = Compiler { path: ABSENT.into(), ..clang() };
    let allowed = format!("--allow-not-compiled={ABSENT}");
    let rounds = tools.join("rounds");
    let own = [&allowed, "--rounds-dir", rounds.to_str().unwrap()];
    let options: Vec<_> = [&JUDGED[..], &own, options].concat();
    let (code, _, ran) = case.run_beside(&absent, STANDARD, &options, "\"-c\"", &[]);
    let out = fs::read_to_string(ran.root.join("stdout")).unwrap();
    let conflicts = fs::read(rounds.join("conflicts.json")).ok();
    let conflicts = conflicts.map(|list| json::parse(&list).unwrap());
    Ended { code, ran, out, conflicts, tools }
}

/// The cross-check refuses the only reader for a command that was not compiled, and
/// nothing offers a release.
fn refused_as_not_compiled(ended: &Ended) {
    let item = ended.refused();
    assert_eq!(what(item), ["proof", "cross_check_unanswered"], "{item:?}");
    let words = format!(
        "the outcome digest is equal, and the cross-check has no answer: {ABSENT} is not on this \
         machine"
    );
    let message = get_str(item, "message").unwrap();
    assert!(message.starts_with(&words), "{message}");
    let [reader] = rows(&ended.ran.summary, "unconfirmed") else { panic!("{}", ended.out) };
    assert_eq!((get_str(reader, "release"), get_str(reader, "now")), (None, Some("refused")));
    assert!(!ended.out.contains("--publish-unconfirmed"), "{}", ended.out);
    // It is not accepted, so not on the front end's reading either.
    assert_eq!(ended.count("front_end_reading_only"), Some(0), "{}", ended.out);
    assert_eq!(ended.count("decided_by_digest"), Some(0), "{}", ended.out);
}

/// A reader that verify cannot decide, and its digest is equal.
fn undecided_call(tag: &str) -> Case {
    program(tag, &format!("static_assert([] {{ return 4; }}() == 4);\n{CALL}"))
}

/// `spec/landed/migrate/WP-953.md` §3: under the cross-check of `first`, a command that
/// no compiler compiled confirms nobody, as without a digest.
#[test]
fn wp971_first_refuses_what_the_cross_check_did_not_compile() {
    let case = undecided_call("absent-first");
    let off = not_compiled("absent-off", &case, &[]);
    assert_eq!((off.code, &*off.ran.patch), (1, ""), "{}", off.out);
    let ended = not_compiled("absent-first", &case, &[&FIRST[..], &[CROSS]].concat());
    refused_as_not_compiled(&ended);
}

/// The same of `only`.
#[test]
fn wp971_only_refuses_what_the_cross_check_did_not_compile() {
    let case = undecided_call("absent-only");
    let ended = not_compiled("absent-only", &case, &[&ONLY[..], &[CROSS]].concat());
    refused_as_not_compiled(&ended);
}

/// A reader that verify accepts ends under the cross-check as without a digest:
/// `--allow-not-compiled` releases it, with its label and exit code. No compiler
/// confirmed it, so it is counted.
#[test]
fn wp971_the_cross_check_releases_what_a_run_without_a_digest_does() {
    let case = program("absent-accepted", CALL);
    let off = not_compiled("accepted-off", &case, &[]);
    for (tag, how) in [("accepted-first", FIRST), ("accepted-only", ONLY)] {
        let ended = not_compiled(tag, &case, &[&how[..], &[CROSS]].concat());
        for ended in [&off, &ended] {
            assert_eq!((ended.code, &ended.conflicts), (4, &None), "{}", ended.out);
            let label = format!("NOT COMPILED: 1 commands, {ABSENT}\n");
            assert!(ended.ran.patch.starts_with(&label), "{}", ended.ran.patch);
        }
        assert_eq!(ended.ran.patch, off.ran.patch);
        assert_eq!(ended.count("front_end_reading_only"), Some(1), "{}", ended.out);
    }
}

/// Without the cross-check nobody asks the compiler, and the reader is accepted on the
/// front end's reading.
#[test]
fn wp971_without_the_cross_check_an_absent_compiler_refuses_nobody() {
    let case = undecided_call("absent-alone");
    for (tag, how) in [("alone-first", FIRST), ("alone-only", ONLY)] {
        let ended = not_compiled(tag, &case, &how);
        ended.published();
        assert_eq!(ended.count("front_end_reading_only"), Some(1), "{}", ended.out);
        assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
    }
}

/// `first` asks the compiler about a reader of which the front end reads no changed
/// file. If that was not compiled, the reader is accepted on the front end's reading
/// alone and is counted.
#[test]
fn wp971_a_reader_that_was_not_compiled_is_on_the_front_ends_reading() {
    let files = [("m.cpp", CALL), ("other.cpp", "int other() { return 1; }\n")];
    let case = Case::new("wp971-counted", &files);
    let ended = not_compiled("counted", &case, &FIRST);
    assert_eq!(ended.code, 4, "{}", ended.out);
    assert!(ended.ran.patch.contains("NOT COMPILED: 1 commands"), "{}", ended.ran.patch);
    assert_eq!(ended.count("front_end_reading_only"), Some(2), "{}", ended.out);
    assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
}

/// `only` with a compiler that finds the image equal: what the digest refuses stays
/// refused, for the digest.
#[test]
fn wp971_the_cross_check_accepts_nobody_that_the_digest_refuses() {
    let clang = |_: &Path| clang().path.display().to_string();
    let options = [&ONLY[..], &[CROSS]].concat();
    let ended = run_by("unnamed-cross", &program("unnamed-cross", UNNAMED), clang, &options);
    refused_for(&ended, "digest_different", "removed");
}

/// The summary says of such a reader that it is refused, whether a compiler was asked
/// about it or not.
#[test]
fn wp971_the_summary_calls_a_reader_that_the_digest_refuses_refused() {
    let clang = |_: &Path| clang().path.display().to_string();
    let case = program("unnamed-now", UNNAMED);
    let now = [("now-cross", &[CROSS][..]), ("now-alone", &[])].map(|(tag, more)| {
        let ended = run_by(tag, &case, clang, &[&ONLY[..], more].concat());
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        let readers = rows(&ended.ran.summary, "unconfirmed").iter();
        readers.map(|of| get_str(of, "now").unwrap().to_owned()).collect::<Vec<_>>()
    });
    assert_eq!(now, [["refused"], ["refused"]]);
}

#[path = "zz_wp971.rs"]
mod zz_wp971;
