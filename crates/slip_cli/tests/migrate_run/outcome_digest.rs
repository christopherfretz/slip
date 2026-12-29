//! WP-953, `spec/landed/migrate/WP-953.md`: `--outcome-digest`. The front end's
//! digest of what a reader resolves to decides it before its compiler does.
use super::emitted_images::{ABSENT, Compiler, Ran, clang, failing};
use super::emitted_rows::clang_for_images;
use super::equal_undecided::{ASK, CAN, Case, dep, moved};
use super::wp463_ladders::rows;
use super::*;

const JUDGED: [&str; 2] = ["--judged-control", "--closed-world"];
const FIRST: [&str; 2] = ["--outcome-digest", "first"];
const ONLY: [&str; 2] = ["--outcome-digest", "only"];
const CROSS: &str = "--cross-check-compiled";
const STANDARD: &str = "c++20";
/// A function that moves and one that calls it.
const CALL: &str = "namespace legacy { inline int g() { return 7; } }
int main() { return legacy::g() - 7; }\n";
/// The same with a class.
const CLASS: &str = "namespace legacy { struct S { int v; }; inline int g() { return 7; } }
int main() { legacy::S s{0}; return legacy::g() - 7 + s.v; }\n";
/// The same with an unnamed class, for which this front end has no key.
const UNNAMED_CLASS: &str =
    "namespace legacy { struct S { union { int i; char c; } u; }; inline int g() { return 7; } }
int main() { legacy::S s{{0}}; return legacy::g() - 7 + s.u.i; }\n";

struct Ended {
    code: i32,
    ran: Ran,
    out: String,
    conflicts: Option<Value>,
    /// Keeps the directory.
    _tools: case_scratch::Scratch,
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
    let options = [&JUDGED[..], &own, options].concat();
    let (code, _, ran) = case.run_beside(&absent, STANDARD, &options, "\"-c\"", &[]);
    let out = fs::read_to_string(ran.root.join("stdout")).unwrap();
    let conflicts = fs::read(rounds.join("conflicts.json")).ok();
    let conflicts = conflicts.map(|list| json::parse(&list).unwrap());
    Ended { code, ran, out, conflicts, _tools: tools }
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
        let new =
            ["decided_by_digest", "digest_table", "digest_unknown_reasons", "digest_different"];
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
/// says: other code, or none.
#[test]
fn wp953_compiled_code_can_contradict_an_equal_digest() {
    let valued =
        format!("#ifndef VALUE\n#define VALUE 7\n#endif\n{}", CALL.replace("7; }", "VALUE; }"));
    let case = program("cross", &valued);
    let options = [&FIRST[..], &[CROSS]].concat();
    let agrees = run_by("agrees", &case, |_| clang().path.display().to_string(), &options);
    agrees.published();
    assert_eq!(agrees.count("decided_by_digest"), Some(1));
    let differs = run_by("differs", &case, |tools| clang_for_images(tools, "-DVALUE=8"), &options);
    let fails = without_a_compiler("fails", &case, &options);
    for ended in [differs, fails] {
        let item = ended.refused();
        assert_eq!(what(item), ["proof", "digest_disagrees"], "{item:?}");
        let message = get_str(item, "message").unwrap();
        assert!(
            message.contains("the outcome digest is equal, compiled code differs"),
            "{message}"
        );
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
const UNNAMED_REASONS: [&str; 2] = ["RefersToUnkeyable(UnnamedClass)", "Unkeyable(UnnamedClass)"];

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

/// The front end's move map cannot select an unnamed namespace, so its members
/// keep the old name in the source.
#[test]
fn known_wrong_wp953_a_member_of_an_unnamed_namespace_is_different() {
    let main = "namespace legacy { namespace { int h() { return 7; } } int g() { return h(); } }
int main() { return legacy::g() - 7; }\n";
    wrongly_different("unnamed", main, "::h()`");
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
