//! The same source occurrence belongs to the pattern and its specialization
//! (`spec/digest.md` §9, `spec/verify.md` §4.4). Exercise migration and a
//! fresh verification of its actual published overlay, then link and run the
//! program before and after.
use super::*;

const HEADER: &str = "namespace legacy {
struct S { const char *p; S(const char *q) : p(q) {} };
}
";
/// `rep` prints the text it was given, so the two programs show it.
const PRELUDE: &str = r##"#include "a.h"
extern "C" int puts(const char *);
int rep(const char *text, int x) { puts(text); return x; }
#define ONE(x) rep(#x, x)
template <class HE> int hw(legacy::S s) { return s.p[0]; }
"##;
const CALL: &str = r#"ONE(hw<T>(legacy::S("123")))"#;
const PATTERN: &str = "template <class T> struct P { int run() { BODY } };\n";
const USE: &str = "int use() { return P<int>().run(); }\nint main() { return use() - '1'; }\n";
const UNUSED: &str = "int main() { return 0; }\n";

/// What `tus` print, linked into one program and run, from the sources or
/// from the image `vfs` lays over them.
fn output(root: &Path, tus: &[&str], vfs: Option<&Path>) -> String {
    let src = root.join("src");
    let exe = root.join(if vfs.is_some() { "after" } else { "before" });
    let mut link = oracle::oracle().link();
    link.arg("-std=c++20").arg(format!("-I{}", src.display()));
    if let Some(vfs) = vfs {
        link.arg("-ivfsoverlay").arg(vfs);
    }
    link.args(tus.iter().map(|tu| src.join(tu))).arg("-o").arg(&exe);
    let built = link.output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let run = proc::built(&exe).output().unwrap();
    assert!(run.status.success(), "{:?}", run.status);
    String::from_utf8(run.stdout).unwrap()
}

/// Migrates `files`, verifies the image when there is one, and runs the
/// program before and after. The two print the same but for the moved name.
fn migrated(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value, Value) {
    let root = test_root(tag);
    let run = wp343_run_at(&root, tag, files, tus, false, None);
    let before = output(&root, tus, None);
    let after = output(&root, tus, Some(&root.join("vfs.json")));
    let moved = run.0.contains("acme::S(\"123\")");
    let want = if moved { before.replace("legacy::S", "acme::S") } else { before };
    assert_eq!(after, want, "{tag}");
    run
}

/// The source moves, and the image is accepted with one changed string for
/// each name of `names`. `deferred` is the number of those accepted on the
/// front end's answer for a pattern, and of these without an instantiation.
fn moves(tag: &str, source: &str, names: &[&str], deferred: Option<(u64, u64)>) {
    let (patch, report, summary) = migrated(tag, &[("a.h", HEADER), ("a.cpp", source)], &["a.cpp"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
    assert_eq!(get_u64(rounds_of(&summary).last().unwrap(), "movers"), Some(1));
    assert!(patch.contains("+namespace acme"), "{patch}");
    assert!(patch.lines().any(|l| l.starts_with('+') && l.contains("acme::S(\"123\")")), "{patch}");
    wp343_verified(tag, &report, &patch);
    let strings = report.get("strings").unwrap();
    let listed = strings.get("listed").unwrap().as_array().unwrap();
    assert!(listed.iter().all(|item| get_u64(item, "count") == Some(1)));
    let mut listed: Vec<_> = listed.iter().map(|item| get_str(item, "name").unwrap()).collect();
    listed.sort_unstable();
    assert_eq!(listed, names, "{strings:?}");
    let Some((count, unwitnessed)) = deferred else {
        assert!(strings.get("deferred").is_none(), "{strings:?}");
        return;
    };
    let rows = strings.get("deferred").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(get_u64(&rows[0], "index"), Some(0));
    assert_eq!(get_u64(&rows[0], "count"), Some(count));
    assert_eq!(get_u64(&rows[0], "unwitnessed"), Some(unwitnessed));
}

fn source(body: &str, uses: &str) -> String {
    format!("{PRELUDE}{}{uses}", PATTERN.replace("BODY", &body.replace('@', CALL)))
}

const BOTH: &[&str] = &["P::run()", "P<int>::run()::<definition>"];

#[test]
fn wp526_typed_call_moves_and_lists_pattern_and_instantiation() {
    moves("wp526-typed", &source("return @;", USE), BOTH, Some((1, 0)));
}

#[test]
fn wp526_nondependent_call_still_uses_same_stream_decay_twice() {
    let known = source("return @;", USE).replace("hw<T>", "hw<int>");
    moves("wp526-known", &known, BOTH, None);
}

#[test]
fn wp526_never_instantiated_is_counted_separately() {
    moves("wp526-only", &source("return @;", UNUSED), &BOTH[..1], Some((1, 1)));
}

#[test]
fn wp526_member_template_and_two_arguments_move() {
    let member = format!(
        "{PRELUDE}struct Q {{ template <class T> int run() {{ return {CALL}; }} }};\n\
         int main() {{ return Q().run<int>() - '1'; }}\n"
    );
    let names = &["Q::run<int>()::<definition>", "template <class> int Q::run()"];
    moves("wp526-member", &member, names, Some((1, 0)));
    let two = source("return TWO(hw<T>(legacy::S(\"123\")), untouched);", USE).replace(
        "#define ONE(x) rep(#x, x)",
        "int both(const char *t, const char *u, int x) { puts(t); puts(u); return x; }\n\
         #define TWO(x, y) both(#x, #y, x)",
    );
    moves("wp526-two", &two, BOTH, Some((1, 0)));
}

#[test]
fn wp526_forwarded_argument_moves() {
    let forwarded = source("return TWO(hw<T>(legacy::S(\"123\")));", USE)
        .replace("template <class HE>", "#define TWO(x) ONE(x)\ntemplate <class HE>");
    moves("wp526-forward", &forwarded, BOTH, Some((1, 0)));
}

/// A lost move, not a wrong image: the front end gives no proof for a use
/// inside a lambda, so the edit is refused and the program stays as it is.
#[test]
fn wp526_lost_move_lambda_in_a_pattern() {
    let text = source("auto f = [] { return @; }; return f();", USE);
    let (patch, _, summary) =
        migrated("wp526-lambda", &[("a.h", HEADER), ("a.cpp", &text)], &["a.cpp"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{patch}");
    assert!(!patch.contains("acme::S"), "{patch}");
}

const GTEST: &str = include_str!("../gstr/gtest_llvm19.h");
/// Bodies for the stand-in classes of the fixture. `Compare` prints both of
/// its expressions.
const GTEST_BODIES: &str = r##"#include "dep/gtest_llvm19.h"
extern "C" int puts(const char *);
namespace testing {
inline Message::Message() {}
inline Message &Message::operator<<(const char *text) { puts(text); return *this; }
inline bool last;
inline AssertionResult::AssertionResult(bool ok) { last = ok; }
inline AssertionResult::operator bool() const { return last; }
inline const char *AssertionResult::failure_message() const { return "failed"; }
namespace internal {
inline AssertHelper::AssertHelper(TestPartResult::Type, const char *, int, const char *text) { puts(text); }
inline AssertHelper::~AssertHelper() {}
inline void AssertHelper::operator=(const Message &) const {}
template <typename T1, typename T2>
AssertionResult EqHelper::Compare(const char *left, const char *right, const T1 &lhs, const T2 &rhs) {
  puts(left);
  puts(right);
  return AssertionResult(lhs == rhs);
}
}
}
"##;

/// LLVM's HashBuilderTest.cpp:273-274 with the real macros of the test
/// library, reduced: a call that depends on the type parameter of a typed
/// test, on both sides of `EXPECT_EQ`. The front end of this revision has
/// no proof for a static member function in a condition variable, so the
/// edit is refused.
#[test]
fn wp526_typed_test() {
    let source = r#"#include "a.h"
#include "gtest_bodies.h"
struct Str { const char *p; Str(const char *q) : p(q) {} };
template <class HE, class V> int hashWithBuilder(V v) { return HE::salt + v.p[0]; }
struct Little { static constexpr int salt = 1; };
struct Big { static constexpr int salt = 2; };
template <class TypeParam> struct HashStdString {
  void TestBody() {
    using HE = TypeParam;
    EXPECT_EQ(hashWithBuilder<HE>(Str("123")), hashWithBuilder<HE>(legacy::S("123")));
  }
};
int main() { HashStdString<Little>().TestBody(); HashStdString<Big>().TestBody(); }
"#;
    let files = [
        ("a.h", HEADER),
        ("dep/gtest_llvm19.h", GTEST),
        ("gtest_bodies.h", GTEST_BODIES),
        ("a.cpp", source),
    ];
    let (patch, _, summary) = migrated("wp526-typed-test", &files, &["a.cpp"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{patch}");
    assert!(!patch.contains("acme::S"), "{patch}");
}

/// One expansion, written in a header, read by two units. Each unit judges
/// what it instantiates: the one whose call reads the array's bound refuses
/// the edit, so no unit gets it.
#[test]
fn wp526_two_readers_of_one_expansion() {
    let header = |second: &str| {
        format!(
            "#pragma once\n{}\n{}",
            PRELUDE
                .replace("int rep", "inline int rep")
                .replace("#define ONE", &format!("{second}\n#define ONE")),
            PATTERN.replace("BODY", &format!("return {CALL};"))
        )
    };
    let hw = "template <class HE> int hw";
    let second = "template <unsigned long N> int rep(const char (&)[N], long) { return int(N); }";
    for (tag, second, result, moved) in [
        ("wp526-readers", "", "int", true),
        // `hw<long>` answers a `long`, so its call selects the overload
        // that reads the bound.
        ("wp526-readers-bound", second, "HE", false),
    ] {
        let t = header(second).replace(hw, &format!("template <class HE> {result} hw"));
        let files = [
            ("a.h", HEADER),
            ("t.h", t.as_str()),
            (
                "a.cpp",
                "#include \"t.h\"\nint other();\nint main() { return P<int>().run() + other() == 0; }\n",
            ),
            ("b.cpp", "#include \"t.h\"\nint other() { return P<long>().run(); }\n"),
        ];
        let (patch, _, summary) = migrated(tag, &files, &["a.cpp", "b.cpp"]);
        let stop = if moved { "refusal_free" } else { "base_verified" };
        assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}\n{patch}");
        assert_eq!(patch.contains("acme::S(\"123\")"), moved, "{tag}\n{patch}");
    }
}
