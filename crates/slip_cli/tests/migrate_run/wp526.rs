//! The same source occurrence belongs to the pattern and its specialization
//! (`spec/digest.md` §9, `spec/verify.md` §4.4). Exercise migration and a
//! fresh verification of its actual published overlay, then link and run the
//! program before and after.
use super::*;
use std::collections::BTreeSet;

const HEADER: &str = "namespace legacy {
struct S { const char *p; S(const char *q) : p(q) {} };
}
";
/// `rep` prints the text it was given, so the two programs show it.
const PRELUDE: &str = r#"#include "a.h"
extern "C" int puts(const char *);
int rep(const char *text, int x) { puts(text); return x; }
#define ONE(x) rep(#x, x)
template <class HE> int hw(legacy::S s) { return s.p[0]; }
"#;
const CALL: &str = r#"ONE(hw<T>(legacy::S("123")))"#;
const PATTERN: &str = "template <class T> struct P { int run() { BODY } };\n";
const USE: &str = "int use() { return P<int>().run(); }\nint main() { return use() - '1'; }\n";
const UNUSED: &str = "int main() { return 0; }\n";

/// What `tus` print, linked into one program and run, from the sources or
/// from the image `vfs` lays over them.
fn output(root: &Path, tus: &[&str], standard: &str, vfs: Option<&Path>) -> String {
    output_with(root, tus, standard, &[], vfs)
}

/// [`output`] of a program compiled with `flags` too.
fn output_with(
    root: &Path,
    tus: &[&str],
    standard: &str,
    flags: &[&str],
    vfs: Option<&Path>,
) -> String {
    let src = root.join("src");
    let exe = root.join(if vfs.is_some() { "after" } else { "before" });
    let mut link = oracle::oracle().link();
    link.arg(format!("-std={standard}")).arg(format!("-I{}", src.display())).args(flags);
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
    migrated_as(tag, files, tus, "c++20", &[])
}

fn migrated_as(
    tag: &str,
    files: &[(&str, &str)],
    tus: &[&str],
    standard: &str,
    options: &[&str],
) -> (String, Value, Value) {
    let root = test_root(tag);
    let run = wp343_run_in(&root, tag, files, tus, false, options, standard, &|_, _| ());
    let before = output(&root, tus, standard, None);
    let after = output(&root, tus, standard, Some(&root.join("vfs.json")));
    let moved = run.0.contains("acme::S(\"123\")");
    let want = if moved { before.replace("legacy::S", "acme::S") } else { before };
    assert_eq!(after, want, "{tag}");
    run
}

/// The causes for which nothing of `files` is published.
fn refused(root: &Path, files: &[(&str, &str)], tus: &[&str]) -> Vec<String> {
    let rounds = root.join("rounds");
    let options = [&ONE_PASS[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    causes_of(root, &wp343_migrate(root, "c++20", files, tus, &options))
}

/// The names in the report's list of unwitnessed patterns.
fn unwitnessed_names(report: &Value) -> Vec<&str> {
    let Some(patterns) = report.get("patterns") else { return Vec::new() };
    let list = patterns.get("unwitnessed").unwrap().as_array().unwrap();
    list.iter().map(|item| get_str(item, "name").unwrap()).collect()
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
    // A pattern with no instantiation is listed with the other unwitnessed
    // patterns; one with a proved decay is not.
    let never = deferred.is_some_and(|(_, unwitnessed)| unwitnessed > 0);
    assert_eq!(unwitnessed_names(&report), if never { &names[..1] } else { &[] });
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

/// The front end does not prove what reads the text of an argument in `files`. The one
/// pass publishes all the same, since the digest of the code differs in the text alone
/// (`spec/landed/migrate/WP-982.md`), and lists the one text, of `name` in `tu`. `moved` is
/// a new line of the patch. Gives what the program prints before and after.
fn publishes_a_text(
    tag: &str,
    files: &[(&str, &str)],
    tu: &str,
    name: &str,
    moved: &str,
) -> [String; 2] {
    let root = test_root(tag);
    let (code, said) = wp343_migrate(&root, "c++20", files, &[tu], &ONE_PASS);
    assert_eq!(code, 0, "{tag}: {said}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {said}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.lines().any(|line| line.strip_prefix('+') == Some(moved)), "{tag}: {patch}");
    let texts = summary.get("accepted_spelled_text").unwrap();
    let items = texts.get("items").unwrap().as_array().unwrap();
    let names: Vec<_> = items.iter().map(|item| get_str(item, "name").unwrap()).collect();
    assert_eq!(names, [name], "{tag}: {texts:?}");
    [None, Some(root.join("vfs.json"))].map(|vfs| output(&root, &[tu], "c++20", vfs.as_deref()))
}

/// The front end gives no proof for a use inside a lambda.
#[test]
fn limit_a_text_of_a_name_in_a_lambda_of_a_pattern() {
    let text = source("auto f = [] { return @; }; return f();", USE);
    let moved = r#"template <class T> struct P { int run() { auto f = [] { return ONE(hw<T>(acme::S("123"))); }; return f(); } };"#;
    let files = [("a.h", HEADER), ("a.cpp", text.as_str())];
    let printed = publishes_a_text("limit-wp526-lambda", &files, "a.cpp", "P<int>::run()", moved);
    // The program prints the text.
    assert_eq!(printed, ["hw<T>(legacy::S(\"123\"))\n", "hw<T>(acme::S(\"123\"))\n"]);
}

/// WP-547. The function that receives the text of an argument, where the front end does not
/// prove that it reads no length (`Unknown`).
fn text_for_an_unknown_receiver(tag: &str, receiver: &str) {
    let lookup = "namespace legacy::detail { inline int fixed() { return 0; } }
using namespace legacy;
using namespace detail;
";
    let source = format!(
        "#include \"dep/lookup.h\"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy::detail {{
struct S {{}};
int f(S) {{ return 1; }}
}}
int CAT(marker_,__LINE__);
{receiver}#define EXPECT(expr) EXPECT_IMPL(expr, #expr)
int main() {{ return EXPECT(detail::f(S{{}})) - 1 + marker_8; }}
namespace legacy {{ int unrelated() {{ return 0; }} }}
"
    );
    let moved =
        "int main() { return EXPECT(::acme::detail::f(::acme::detail::S{})) - 1 + marker_8; }";
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", lookup)];
    // The receiver drops the text, and the program returns 0 before and after.
    assert_eq!(publishes_a_text(tag, &files, "m.cpp", "main()", moved), ["", ""]);
}

#[test]
fn limit_a_text_that_a_member_function_receives() {
    text_for_an_unknown_receiver(
        "limit-wp547-member",
        "struct Checker { int check(int value, const char *) const { return value; } };
#define EXPECT_IMPL(expr, diagnostic) Checker{}.check((expr), diagnostic)
",
    );
}

#[test]
fn limit_a_text_that_a_constexpr_function_receives() {
    text_for_an_unknown_receiver(
        "limit-wp547-constexpr",
        "constexpr int check(int value, const char *) { return value; }
#define EXPECT_IMPL(expr, diagnostic) check((expr), diagnostic)
",
    );
}

const GTEST: &str = include_str!("../gstr/gtest_llvm19.h");
/// Bodies for the stand-in classes of the fixture. `Compare` prints both of
/// its expressions.
const GTEST_BODIES: &str = r#"#include "dep/gtest_llvm19.h"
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
"#;

/// LLVM's HashBuilderTest.cpp:273-274 with the real macros of the test
/// library, reduced: a call that depends on the type parameter of a typed
/// test, on both sides of `EXPECT_EQ`, at C++20 and C++23. The macro calls a
/// static member function in a condition variable. The report names the
/// pattern and both instantiations.
#[test]
fn wp526_typed_test_moves() {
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
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp526-typed-test-{standard}");
        let (patch, report, summary) = migrated_as(&tag, &files, &["a.cpp"], standard, &[]);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{patch}");
        assert!(patch.contains("hashWithBuilder<HE>(acme::S(\"123\"))"), "{patch}");
        wp343_verified(&tag, &report, &patch);
        assert!(unwitnessed_names(&report).is_empty());
        let listed = report.get("strings").unwrap().get("listed").unwrap().as_array().unwrap();
        let listed: BTreeSet<_> = listed
            .iter()
            .map(|item| (get_str(item, "name").unwrap(), get_u64(item, "count").unwrap()))
            .collect();
        let expected = [
            ("HashStdString::TestBody()", 1),
            ("HashStdString<Big>::TestBody()::<definition>", 1),
            ("HashStdString<Little>::TestBody()::<definition>", 1),
        ];
        assert_eq!(listed, expected.into(), "{tag}");
    }
}

/// One expansion, written in a header, read by two units. Each unit judges
/// what it instantiates: the one whose call reads the array's bound refuses
/// the edit, so nothing is published.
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
        let tus = ["a.cpp", "b.cpp"];
        if !moved {
            let causes = refused(&test_root(tag), &files, &tus);
            assert_eq!(causes, ["Changed t.h:9", "DerivedChanged t.h:9"], "{tag}");
            continue;
        }
        let (patch, _, summary) = migrated(tag, &files, &tus);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}\n{patch}");
        assert!(patch.contains("acme::S(\"123\")"), "{tag}\n{patch}");
    }
}

/// Two patterns of one unit, one instantiated: the residue names the other.
#[test]
fn wp526_only_the_pattern_without_an_instantiation_is_residue() {
    let text = source("return @;", USE).replace(
        "int use()",
        &format!("template <class T> struct N {{ int run() {{ return {CALL}; }} }};\nint use()"),
    );
    let (patch, report, _) =
        migrated("wp526-two-patterns", &[("a.h", HEADER), ("a.cpp", &text)], &["a.cpp"]);
    let edited = |l: &&str| l.starts_with('+') && l.contains("acme::S(\"123\")");
    assert_eq!(patch.lines().filter(edited).count(), 2, "{patch}");
    assert_eq!(unwitnessed_names(&report), ["N::run()"]);
}

/// The report of the image published under `root`, verified on a plan that
/// declares the closed world.
fn closed_world_report(root: &Path) -> Value {
    let path = |name: &str| root.join(name);
    let slip = |args: &[&dyn AsRef<std::ffi::OsStr>], codes: &[i32]| {
        let args: Vec<OsString> = args.iter().map(|a| a.as_ref().to_owned()).collect();
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert!(codes.contains(&code), "{args:?}: {code}\n{out}\n{err}");
        out
    };
    let store = path("closed-store");
    let src = path("src");
    let cdb = src.join("compile_commands.json");
    let out = slip(&[&"plan", &"--db", &cdb, &"--store", &store, &"--closed-world"], &[0]);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let owned: [&dyn AsRef<std::ffi::OsStr>; 4] = [&"--owned", &src, &"-j", &"1"];
    slip(
        &[&[&"parse" as &dyn AsRef<_>, &"--plan", &plan, &"--store", &store], &owned[..]].concat(),
        &[0],
    );
    let summary = json::parse(&fs::read(path("summary.json")).unwrap()).unwrap();
    let overlay = get_str(&summary, "overlay").unwrap();
    let id = Digest::from_hex(overlay).unwrap();
    wp343_publish_overlay(&path("migrate-store"), &store, &id);
    let (declared, report) = (path("declared.decl"), path("closed-report.json"));
    slip(
        &[
            &"verify",
            &"--round",
            &"1",
            &"-j",
            &"1",
            &"--plan",
            &plan,
            &"--store",
            &store,
            &"--overlay",
            &overlay,
            &"--declared",
            &declared,
            &"--report",
            &report,
        ],
        &[0, 1],
    );
    json::parse(&fs::read(report).unwrap()).unwrap()
}

/// A known limit, pinned: the closed-world premise (`spec/verify.md` §1.1).
/// A header has a template that a.cpp includes and does not instantiate.
/// b.cpp instantiates it with `long`, and there the edit changes what the
/// program does. With both units in the set b.cpp refuses and nothing is
/// published. With b.cpp outside the set nobody sees that instantiation:
/// the image is published and b.cpp prints another number.
///
/// - `string`: the call reads the bound of the stringized argument, so
///   b.cpp goes from 24 to 22 (`legacy` is two characters longer than
///   `acme`). The report names the pattern, and accepts the unit only by
///   outcome and only under the closed-world premise.
/// - `lookup`: the same family with no stringized argument, and older than
///   it: b.cpp adds an overload that the lookup by the argument's namespace
///   finds before the move and not after, so it goes from 50 to 7. No
///   record of a.cpp shows it.
///
/// A file in an owned directory that no unit reads is no such case: the run
/// stops with `closure_gap`. So b.cpp lies outside of every owned path.
#[test]
fn wp526_a_unit_outside_the_set_can_change_known_limit() {
    let string = r#"#pragma once
#include "a.h"
inline int rep(const char *, int) { return 7; }
template <unsigned long N> int rep(const char (&)[N], long) { return int(N); }
#define ONE(x) rep(#x, x)
template <class T> T hw(legacy::S s) { return T(s.p[0]); }
template <class T> struct P { int run() { return ONE(hw<T>(legacy::S("123"))); } };
"#;
    let lookup = r#"#pragma once
#include "a.h"
template <class X, class U> int pick(X, U) { return 7; }
template <class T> struct P { int run() { return pick(legacy::S("123"), T(1)); } };
"#;
    let overload = "namespace legacy { template <class X> int pick(X, long) { return 50; } }\n";
    let a = "#include \"t.h\"\nint a() { return 0; }\n";
    for (tag, header, extra, before, after, listed) in [
        ("wp526-outside-string", string, "", "24\n", "22\n", &["P::run()"][..]),
        ("wp526-outside-lookup", lookup, overload, "50\n", "7\n", &[]),
    ] {
        let b = format!(
            "#include \"t.h\"\nextern \"C\" int printf(const char *, ...);\n{extra}\
             int main() {{ printf(\"%d\\n\", P<long>().run()); }}\n"
        );
        let files = [("a.h", HEADER), ("t.h", header), ("a.cpp", a)];
        // b.cpp is outside: the set has a.cpp alone.
        let root = test_root(tag);
        fs::create_dir_all(root.join("ext")).unwrap();
        fs::write(root.join("ext/b.cpp"), &b).unwrap();
        let (patch, report, summary) = wp343_run_at(&root, tag, &files, &["a.cpp"], false);
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}\n{patch}");
        let tus = ["a.cpp", "../ext/b.cpp"];
        assert_eq!(output(&root, &tus, "c++20", None), before, "{tag}");
        assert_eq!(
            output(&root, &tus, "c++20", Some(&root.join("vfs.json"))),
            after,
            "{tag}\n{patch}"
        );
        assert_eq!(unwitnessed_names(&report), listed, "{tag}");
        let closed = closed_world_report(&root);
        let tier = if listed.is_empty() { "verified" } else { "verified_by_outcome" };
        assert_eq!(get_str(&closed, "outcome_verdict"), Some(tier), "{tag}: {closed:?}");
        assert_eq!(unwitnessed_names(&closed), listed, "{tag}");
        if listed.is_empty() {
            continue;
        }
        // Both in the set: nothing is published.
        let files = [("a.h", HEADER), ("t.h", header), ("a.cpp", a), ("b.cpp", b.as_str())];
        let tus = ["a.cpp", "b.cpp"];
        let tag = &format!("{tag}-in");
        let root = test_root(tag);
        assert_eq!(
            refused(&root, &files, &tus),
            ["Changed t.h:7", "DerivedChanged t.h:7"],
            "{tag}"
        );
        assert_eq!(output(&root, &tus, "c++20", None), before, "{tag}");
    }
}

/// A header template whose call selects between `rep(const char *, int)` and
/// what `overload` adds.
fn header_with(overload: &str) -> String {
    format!(
        "#pragma once\n#include \"a.h\"\ninline int rep(const char *, int) {{ return 7; }}\n\
         {overload}#define ONE(x) rep(#x, x)\n\
         template <class T> T hw(legacy::S s) {{ return T(s.p[0]); }}\n\
         {}",
        PATTERN.replace("BODY", &format!("return {CALL};"))
    )
}

/// A known limit, pinned (`spec/verify.md` §1.1): a.cpp instantiates the
/// pattern with a call that decays the literal, so the site has its witness
/// and nothing is listed. b.cpp, outside the set, instantiates it with a type
/// of its own, whose overload reads the bound: 24 before, 22 after. The
/// closed world changes nothing in the verdict.
#[test]
fn wp526_a_witnessed_pattern_can_change_an_outside_unit_known_limit() {
    let tag = "wp526-outside-witnessed";
    let root = test_root(tag);
    let outside = r#"#include "t.h"
extern "C" int printf(const char *, ...);
namespace q {
struct Q { int n; Q(int k) : n(k) {} };
template <unsigned long N> int rep(const char (&)[N], Q) { return int(N); }
}
int a();
int main() { printf("%d %d\n", a(), P<q::Q>().run()); }
"#;
    fs::create_dir_all(root.join("ext")).unwrap();
    fs::write(root.join("ext/b.cpp"), outside).unwrap();
    let header = header_with("");
    let a = "#include \"t.h\"\nint a() { return P<int>().run(); }\n";
    let files = [("a.h", HEADER), ("t.h", header.as_str()), ("a.cpp", a)];
    let (patch, report, _) = wp343_run_at(&root, tag, &files, &["a.cpp"], false);
    let tus = ["a.cpp", "../ext/b.cpp"];
    assert_eq!(output(&root, &tus, "c++20", None), "7 24\n");
    assert_eq!(output(&root, &tus, "c++20", Some(&root.join("vfs.json"))), "7 22\n", "{patch}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{patch}");
    assert!(unwitnessed_names(&report).is_empty(), "{report:?}");
    let closed = closed_world_report(&root);
    assert_eq!(get_str(&closed, "outcome_verdict"), Some("verified"), "{closed:?}");
    assert!(unwitnessed_names(&closed).is_empty(), "{closed:?}");
}

/// A known limit, pinned: the instantiation stands in a branch of a.cpp that
/// the only command of the set leaves out. The run reads the file and not
/// the branch, so the program built with it goes from 24 to 22. No observer
/// instantiates the pattern, so the site is listed, and without the closed
/// world the verdict beside the list is `verified`.
#[test]
fn wp526_an_uncompiled_branch_can_change_known_limit() {
    let tag = "wp526-uncompiled-branch";
    let root = test_root(tag);
    let header = header_with(
        "template <unsigned long N> int rep(const char (&)[N], long) { return int(N); }\n",
    );
    let a = r#"#include "t.h"
extern "C" int printf(const char *, ...);
#ifndef EXT
int a() { return 0; }
#else
int main() { printf("%d\n", P<long>().run()); }
#endif
"#;
    let files = [("a.h", HEADER), ("t.h", header.as_str()), ("a.cpp", a)];
    let (patch, report, _) = wp343_run_at(&root, tag, &files, &["a.cpp"], false);
    let vfs = root.join("vfs.json");
    let run = |vfs| output_with(&root, &["a.cpp"], "c++20", &["-DEXT"], vfs);
    assert_eq!((run(None).as_str(), run(Some(&vfs)).as_str()), ("24\n", "22\n"), "{patch}");
    assert_eq!(unwitnessed_names(&report), ["P::run()"], "{patch}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{patch}");
}

/// A pattern without a witness is listed. On a plan without the closed world
/// the verdict beside the list is `verified`; on one with it the site is
/// accepted by outcome and the strict verdict is not reached.
#[test]
fn wp526_an_unwitnessed_pattern_with_and_without_the_closed_world() {
    let tag = "wp526-premise";
    let root = test_root(tag);
    let header = header_with("");
    let a = "#include \"t.h\"\nint a() { return 0; }\n";
    let files = [("a.h", HEADER), ("t.h", header.as_str()), ("a.cpp", a)];
    let (patch, report, _) = wp343_run_at(&root, tag, &files, &["a.cpp"], false);
    assert_eq!(unwitnessed_names(&report), ["P::run()"], "{patch}");
    assert_eq!(get_str(&report, "verdict"), Some("verified"), "{patch}");
    let closed = closed_world_report(&root);
    assert_eq!(unwitnessed_names(&closed), ["P::run()"]);
    assert_eq!(get_str(&closed, "verdict"), Some("not_verified"));
    assert_eq!(get_str(&closed, "outcome_verdict"), Some("verified_by_outcome"));
}

/// `spec/verify.md` §1.1, last sentences: an owned unit that no command reads
/// stops the run, unless it has no command in the compilation database and
/// `--unobserved` names it. Named, it changes in the same way (KNOWN LIMIT:
/// accepted although the unobserved unit's value changes), and in this
/// witnessed form nothing is listed.
#[test]
fn unobserved_owned_unit_can_change_when_named() {
    let outside = r#"#include "../t.h"
extern "C" int printf(const char *, ...);
namespace q {
struct Q { int n; Q(int k) : n(k) {} };
template <unsigned long N> int rep(const char (&)[N], Q) { return int(N); }
}
int main() { printf("%d\n", P<q::Q>().run()); }
"#;
    let header = header_with("");
    let a = "#include \"t.h\"\nint a() { return P<int>().run(); }\n";
    let files = [("a.h", HEADER), ("t.h", header.as_str()), ("a.cpp", a), ("sub/e.cpp", outside)];
    for placed in [false, true] {
        let tag = &format!("stringized-unobserved-{placed}");
        let root = test_root(tag);
        let sub = root.join("src/sub");
        fs::create_dir_all(&sub).unwrap();
        let mut options = vec!["--unobserved", sub.to_str().unwrap()];
        if placed {
            options.push("--placement-assumptions");
        }
        let (patch, report, summary) =
            wp343_run_in(&root, tag, &files, &["a.cpp"], false, &options, "c++20", &|_, _| ());
        assert_eq!(get_u64(&summary, "unobserved_count"), Some(1), "{summary:?}");
        let tus = ["sub/e.cpp"];
        assert_eq!(output(&root, &tus, "c++20", None), "24\n");
        assert_eq!(output(&root, &tus, "c++20", Some(&root.join("vfs.json"))), "22\n", "{patch}");
        assert_eq!(get_str(&report, "verdict"), Some("verified"), "{patch}");
        assert!(unwitnessed_names(&report).is_empty(), "{report:?}");
    }
    // Not named: the run stops.
    let root = test_root("stringized-unobserved-none");
    let src = root.join("src");
    fs::create_dir_all(src.join("sub")).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["a.cpp"], "c++20");
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
    ] {
        args.extend([flag.into(), path.into_os_string()]);
    }
    args.extend(one_pass(&[]));
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 2, "{out}\n{err}");
    assert!(err.contains("closure_gap:") && err.contains("e.cpp"), "{err}");
    assert!(!root.join("final.patch").exists());
}
