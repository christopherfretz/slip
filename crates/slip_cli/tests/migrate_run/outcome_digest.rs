//! WP-953, `spec/landed/migrate/WP-953.md`: `--outcome-digest`. The front end's
//! digest of what a reader resolves to decides it before its compiler does.
use super::emitted_images::{ABSENT, Compiler, Ran, clang, failing};
use super::emitted_rows::clang_for_images;
use super::equal_undecided::{ASK, CAN, Case, NOT_CLOSED, dep, moved};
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
pub(super) const CALL: &str = "namespace legacy { inline int g() { return 7; } }
int main() { return legacy::g() - 7; }\n";
/// The same with a class.
pub(super) const CLASS: &str =
    "namespace legacy { struct S { int v; }; inline int g() { return 7; } }
int main() { legacy::S s{0}; return legacy::g() - 7 + s.v; }\n";
/// The front end can key the unnamed member type by its ordinal in S.
const UNNAMED_MEMBER: &str =
    "namespace legacy { struct S { union { int i; char c; } u; }; inline int g() { return 7; } }
int main() { legacy::S s{{0}}; return legacy::g() - 7 + s.u.i; }\n";
/// An object at namespace scope does not give its type a linkage name.
const UNNAMED_CLASS: &str = "static union { int i; char c; } u;
namespace legacy { inline int g() { return 7; } }
int main() { return legacy::g() - 7 + u.i; }\n";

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
    run_with(tag, case, STANDARD, compiler, options)
}

/// The same with another standard.
fn run_with(
    tag: &str,
    case: &Case,
    standard: &str,
    compiler: impl FnOnce(&Path) -> String,
    options: &[&str],
) -> Ended {
    run_at(tag, case, compiler, options, (standard, "\"-c\""))
}

/// [`run_by`] with the standard and the words that stand for `-c` in the commands.
fn run_at(
    tag: &str,
    case: &Case,
    compiler: impl FnOnce(&Path) -> String,
    options: &[&str],
    (standard, level): (&str, &str),
) -> Ended {
    let tools = test_root(&format!("wp953-tools-{tag}"));
    let absent = Compiler { path: ABSENT.into(), ..clang() };
    let instead = format!("{ABSENT}={}", compiler(&tools));
    let rounds = tools.join("rounds");
    let own = ["--compiler", &instead, "--rounds-dir", rounds.to_str().unwrap()];
    let judged = if options.contains(&OPEN_WORLD) { &JUDGED[..1] } else { &JUDGED[..] };
    let options = options.iter().copied().filter(|option| *option != OPEN_WORLD);
    let options: Vec<_> = judged.iter().copied().chain(own).chain(options).collect();
    let (code, _, ran) = case.run_beside(&absent, standard, &options, level, &[]);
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
    assert_eq!(what(without.refused()), ["proof", "compiled/not_compared"]);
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
            "digest_rows_not_live_unequal",
            "map_entries_dropped",
            "map_refusals",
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

/// A stay that the policy declares is one in the digest too: the front end is told
/// of the namespace that moves and of what stays in it. As a mover it would have the
/// new name in the source alone, and the reader would go to its compiler, which
/// fails.
#[test]
fn wp953_a_declared_stay_is_a_stay_of_the_digest() {
    let main = "namespace legacy {
inline int g() { return 3; }
inline int stays() { return 4; }
}
int main() { return legacy::g() + legacy::stays() - 7; }\n";
    let case = Case::with_policy("wp953-stay", "stay legacy::stays()\n", &[("m.cpp", main)]);
    let ended = equal_without_a_compiler("stay", &case);
    assert!(ended.ran.patch.contains("acme::g()"), "{}", ended.ran.patch);
    assert!(!ended.ran.patch.contains("acme::stays()"), "{}", ended.ran.patch);
}

/// So is what a file declares that the run does not own. The front end is told
/// apart of a specialization that stays.
#[test]
fn wp956_a_read_only_entity_is_a_stay_of_the_digest() {
    let dep = "namespace legacy {
struct Dep { int v; };
inline int dep(Dep d) { return d.v; }
template <class T> struct Box { int v = 1; };
template <> struct Box<char> { int v = 0; };
template <class T> struct Box<T *> { int v = 0; };
}\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { namespace { int h() { return 3; } } inline int g() { return h(); } }
int main() {
  return legacy::g() + legacy::dep({4}) - 7 + legacy::Box<char>().v + legacy::Box<int *>().v;
}\n";
    let case = Case::new("wp956-read-only", &[("dep/dep.h", dep), ("m.cpp", main)]);
    equal_without_a_compiler("read-only", &case);
}

/// One overload stays and its two siblings move: a stay is an entity, not a name.
#[test]
fn wp956_one_overload_stays_and_its_siblings_move() {
    let main = "namespace legacy {
inline int f(char) { return 1; }
inline int f(int) { return 2; }
inline int f(long) { return 4; }
}
int main() { return legacy::f('a') + legacy::f(0) + legacy::f(0L) - 7; }\n";
    let case = Case::with_policy("wp956-overload", "stay legacy::f(char)\n", &[("m.cpp", main)]);
    let ended = equal_without_a_compiler("overload", &case);
    assert!(
        ended.ran.patch.contains("legacy::f('a') + acme::f(0) + acme::f(0L)"),
        "{}",
        ended.ran.patch
    );
}

/// The front end cannot leave a member of an unnamed namespace behind. The reader's
/// digest is `unknown` with the front end's name for that, and the compiler is asked.
#[test]
fn wp956_a_stay_in_an_unnamed_namespace_is_unknown() {
    let main = "namespace legacy {
namespace { int stay() { return 3; } }
inline int g() { return 4; }
}
int main() { return legacy::stay() + legacy::g() - 7; }\n";
    let policy = "stay legacy::(anonymous namespace)::stay()\n";
    let case = Case::with_policy("wp956-unnamed-stay", policy, &[("m.cpp", main)]);
    let why = "StayInUnnamedNamespace: `legacy::(anonymous namespace)::stay()`";
    unknown_for("unnamed-stay", &case, why, "m.cpp:2");
}

/// WP-958 §1. A namespace can merge into one that already has members.
#[test]
fn wp956_an_occupied_destination_is_equal() {
    let main = "namespace acme { inline int there() { return 3; } }
namespace legacy { inline int g() { return 4; } }
int main() { return acme::there() + legacy::g() - 7; }\n";
    let ended = equal_without_a_compiler("occupied", &program("occupied", main));
    assert_eq!(ended.table("accepted", "equal"), 1);
}

/// The reason of a source whose move the front end refuses with `words`, which name what is
/// at `places` below `src` (WP-1047).
fn placed(ended: &Ended, words: &str, places: &[&str]) -> String {
    placed_in(&format!("{}/", ended.ran.root.join("src").display()), words, places)
}

/// [`placed`] with `src` before each place. The list has them below the root.
fn placed_in(src: &str, words: &str, places: &[&str]) -> String {
    let places: Vec<_> = places.iter().map(|at| format!("{src}{at}")).collect();
    let at = places.join(" and ");
    format!("source: the front end refuses the move of the plan: {words}, at {at}")
}

/// The front end refuses the map of the reader with `error` at `place`. The records accept the
/// reader, and the compiler has the last word as without the digest.
fn unknown_for(tag: &str, case: &Case, error: &str, place: &str) {
    let clang = |_: &Path| clang().path.display().to_string();
    let ended = run_by(tag, case, clang, &FIRST);
    ended.published();
    assert_eq!(ended.count("decided_by_digest"), Some(0), "{}", ended.out);
    assert_eq!(ended.table("accepted", "unknown"), 1, "{}", ended.out);
    assert_eq!(ended.reasons(), [placed(&ended, error, &[place])]);
}

/// The digest accepts the reader, with `first` and a compiler that fails if it runs.
fn equal_without_a_compiler(tag: &str, case: &Case) -> Ended {
    let ended = without_a_compiler(tag, case, &FIRST);
    ended.published();
    assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
    ended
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
    for (tag, main, reading_only) in
        [("accepts", CALL, Some(2)), ("refuses", UNNAMED_CLASS, Some(1))]
    {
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
namespace legacy { template <class T> int h() {
  bool least = 1u <= T(1);
  return sizeof(char[1u <= T(1) ? 1 : 2]) + least - 1;
} }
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

/// Verify leaves the closure in the `static_assert` undecided, and the digest does not
/// know the reader either. So nothing changes: `first` asks the compiler, and `only`
/// refuses.
#[test]
fn wp953_an_unknown_digest_accepts_nothing() {
    let main = format!("static_assert([] {{ return 4; }}() == 4);\n{UNNAMED_CLASS}");
    let case = program("unknown", &main);
    let clang = |_: &Path| clang().path.display().to_string();
    let ended = run_by("unknown", &case, clang, &FIRST);
    ended.published();
    let decided =
        ["decided_by_digest", "decided_by_compiler_equal_rows"].map(|key| ended.count(key));
    assert_eq!(decided, [Some(0), Some(1)], "{}: {}", ended.ran.at, ended.out);
    assert_eq!(ended.table("undecided", "unknown"), 1);
    assert_eq!(ended.reasons(), UNNAMED_REASONS);
    refused_for(&without_a_compiler("unknown-only", &case, &ONLY), "digest_unknown", "unknown");
}

/// Why the digest does not know [`UNNAMED_CLASS`].
const UNNAMED_REASONS: [&str; 3] = [
    "image: Unkeyable(UnnamedClass)",
    "source: RefersToUnkeyable(UnnamedClass)",
    "source: Unkeyable(UnnamedClass)",
];

/// The compiler of the command decides this reader without the option, for the
/// constant that a lambda asks for. The digest knows what the lambda resolves to.
#[test]
fn wp956_a_constant_that_a_lambda_asks_for_is_equal() {
    let own = CAN.replace("MOVED", "int g() { return 0; }");
    let own = own.replace("FIRST", "7").replace("SECOND", "50");
    let main = format!("{own}int main() {{ char a[{ASK}]; return sizeof a + legacy::g(); }}\n");
    // The destination is a free path here.
    let dep = dep("other").replace("namespace acme", "namespace apart");
    let case = Case::new("wp956-asked", &[("dep/dep.h", &dep), ("m.cpp", &main)]);
    let ended = without_a_compiler("asked", &case, &FIRST);
    assert_eq!(ended.code, 0, "{}: {}", ended.ran.at, ended.out);
    moved(&ended.ran, &clang(), STANDARD, [7, 7]);
    assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
    assert_eq!(ended.table("undecided", "equal"), 1, "{}", ended.out);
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
    let case = program("unnamed-class", UNNAMED_CLASS);
    let ended = without_a_compiler("unnamed-class", &case, &ONLY);
    refused_for(&ended, "digest_unknown", "unknown");
    assert_eq!(ended.reasons(), UNNAMED_REASONS);
}

/// A class that moves is a row of the digest.
#[test]
fn wp956_a_class_is_equal() {
    let case = program("class", CLASS);
    for option in [FIRST, ONLY] {
        let ended = without_a_compiler("class", &case, &option);
        ended.published();
        assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
    }
}

/// A right image of which the digest is equal only in its core.
const CORE: &str = "namespace legacy {
inline int g() { if (false) (void)__PRETTY_FUNCTION__[0]; return 7; }
}
int main() { return legacy::g() - 7; }\n";

/// The name that a function has of itself is other text after the move. It is in no
/// code here, so the records and the compiler accept the reader. The digest is equal
/// only in its core, which accepts nothing, and `only` refuses. The item is the one
/// of WP-963.
#[test]
fn wp956_equal_in_core_accepts_nothing() {
    let case = program("core", CORE);
    let clang = |_: &Path| clang().path.display().to_string();
    let first = run_by("core", &case, clang, &FIRST);
    first.published();
    assert_eq!(first.count("decided_by_digest"), Some(0), "{}", first.out);
    assert_eq!(first.table("accepted", "equal_in_core"), 1, "{}", first.out);
    refused_for_a_name(&run_by("core-only", &case, clang, &ONLY));
}

/// Nothing is published, and the only item is that a name's text differs (WP-963).
fn refused_for_a_name(ended: &Ended) {
    let item = ended.refused();
    assert_eq!(what(item), ["change/name_text", "name_text"], "{item:?}");
    let [row] = rows(get_field(item, "evidence").unwrap(), "digest") else { panic!("{item:?}") };
    assert_eq!(get_str(row, "verdict"), Some("equal_in_core"));
}

/// The members of an unnamed namespace move with the namespace around it, also
/// where something else in that one stays.
#[test]
fn wp956_a_member_of_an_unnamed_namespace_is_equal() {
    let main = "namespace legacy { namespace { int h() { return 7; } } int g() { return h(); } }
int main() { return legacy::g() - 7; }\n";
    equal_without_a_compiler("unnamed", &program("unnamed", main));
    let main = "namespace legacy {
namespace { int h() { return 3; } }
int g() { return h(); }
int stays() { return 4; }
}
int main() { return legacy::g() + legacy::stays() - 7; }\n";
    let policy = "stay legacy::stays()\n";
    let case = Case::with_policy("wp956-unnamed-beside", policy, &[("m.cpp", main)]);
    equal_without_a_compiler("unnamed-beside", &case);
}

/// The key of a function template has the expression in its return type. A template
/// that is called there by a qualified name moves in it, also beside a stay.
#[test]
fn wp956_a_qualified_call_in_a_signature_is_equal() {
    let main = "namespace legacy { namespace in { template <class T> int k(T) { return 7; } }
template <class T> auto f(T t) -> decltype(in::k(t)) { return in::k(t); }
inline int stays() { return 0; } }
int main() { return legacy::f(0) - 7 + legacy::stays(); }\n";
    equal_without_a_compiler("signature", &program("signature", main));
    let policy = "stay legacy::stays()\n";
    let case = Case::with_policy("wp956-signature-beside", policy, &[("m.cpp", main)]);
    equal_without_a_compiler("signature-beside", &case);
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
/// refused, for the digest. The item is the one of WP-963.
#[test]
fn wp971_the_cross_check_accepts_nobody_that_the_digest_refuses() {
    let clang = |_: &Path| clang().path.display().to_string();
    let options = [&ONLY[..], &[CROSS]].concat();
    let ended = run_by("core-cross", &program("core-cross", CORE), clang, &options);
    refused_for_a_name(&ended);
}

/// The summary says of such a reader that it is refused, whether a compiler was asked
/// about it or not.
#[test]
fn wp971_the_summary_calls_a_reader_that_the_digest_refuses_refused() {
    let clang = |_: &Path| clang().path.display().to_string();
    let case = program("core-now", CORE);
    let now = [("now-cross", &[CROSS][..]), ("now-alone", &[])].map(|(tag, more)| {
        let ended = run_by(tag, &case, clang, &[&ONLY[..], more].concat());
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
        let readers = rows(&ended.ran.summary, "unconfirmed").iter();
        readers.map(|of| get_str(of, "now").unwrap().to_owned()).collect::<Vec<_>>()
    });
    assert_eq!(now, [["refused"], ["refused"]]);
}

#[path = "outcome_digest/wp958.rs"]
mod wp958;

#[path = "outcome_digest/wp967.rs"]
mod wp967;

#[path = "outcome_digest/wp978.rs"]
mod wp978;

#[path = "outcome_digest/wp979.rs"]
mod wp979;

#[path = "outcome_digest/wp982.rs"]
mod wp982;

#[path = "outcome_digest/wp984.rs"]
mod wp984;

#[path = "outcome_digest/wp986.rs"]
mod wp986;

#[path = "outcome_digest/wp986_engine.rs"]
mod wp986_engine;

#[path = "outcome_digest/wp990.rs"]
mod wp990;

#[path = "outcome_digest/wp1046.rs"]
mod wp1046;

#[path = "outcome_digest/wp1047.rs"]
mod wp1047;

#[path = "outcome_digest/wp1055.rs"]
mod wp1055;
#[path = "outcome_digest/zz_wp1055_body.rs"]
mod zz_wp1055_body;
