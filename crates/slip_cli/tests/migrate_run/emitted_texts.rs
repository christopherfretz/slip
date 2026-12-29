//! The texts, numbers and names of types in which what an image emits can
//! differ from its source (`spec/landed/migrate/WP-713.md` §4). In each wrong
//! program the image takes another overload, for `struct legacy::S` names
//! another type there. Its right twin has no such second type.

use std::collections::BTreeSet;

use super::emitted_images::{Compiler, LADDERS, Program, Ran, STANDARDS, clang, gccs};
use super::wp463_ladders::rows;
use super::*;

const LEVELS: [&str; 2] = ["-O0", "-O2"];
/// How the reason begins for which an image with another text is refused, right or
/// wrong, and how it ends, by the conditions of the rule.
const CHANGED: &str = "and a changed text is not accepted yet: ";
const NO_PAIR: &str = "and a changed text is not accepted yet: no accepted pair";
const TWO_WAYS: &str = "and a changed text is not accepted yet: one text printed two ways";
const MORE: &str = ": the space changes more than texts";
const ONE_SIDE: &str =
    "and a changed text is not accepted yet: it comes from a printed argument on one side only";
const NOT_PRINTED: &str =
    "and a changed text is not accepted yet: it does not come from a printed argument";

/// What makes the image take the other overload. In each program `any` calls
/// that one too, so that the source has its symbol. No rule touches it, and a
/// symbol that only the image had would be without a name.
const SECOND: &str = "namespace acme { namespace { typedef int S; } }\n";
const SPACE: &str = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
inline int one() { return 1; }
}
";
/// The destination has a type before the move, in a header that no run edits.
const PRESENT: &str = "#pragma once\nnamespace acme { struct Present {}; }\n";
const SAID: &str = "const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
";

fn compilers(what: &str) -> Vec<Compiler> {
    let mut all = gccs(what);
    all.push(clang());
    all
}

/// Runs `main` for every compiler, standard, level and mode.
fn each(tag: &str, main: &str, check: impl Fn(&Compiler, &str, &Ran)) {
    each_with(tag, PRESENT, main, check);
}

/// The same with `dep` for the header.
fn each_with(tag: &str, dep: &str, main: &str, check: impl Fn(&Compiler, &str, &Ran)) {
    let program = Program { tag, dep, main };
    for compiler in compilers("the texts that a program emits") {
        for standard in STANDARDS {
            for level in LEVELS {
                for mode in LADDERS {
                    let ran = program.run_with(&compiler, standard, mode, &[level]);
                    check(&compiler, standard, &ran);
                }
            }
        }
    }
}

/// Nothing is published, and the comparison says why.
fn refused(ran: &Ran, parts: &[&str]) {
    assert_eq!(ran.patch, "", "{}", ran.at);
    refused_for(ran, parts);
}

/// The comparison refuses the first image for one of these reasons.
fn refused_for(ran: &Ran, parts: &[&str]) {
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}: {}", ran.at, ran.said) };
    let why = get_str(reader, "reason").unwrap();
    assert!(parts.iter().any(|part| why.contains(part)), "{}: {why}", ran.at);
    ran.not_any(reader);
}

/// Refuses the wrong image of a program with [`SECOND`]. Clang does not
/// compile it.
fn refused_with_gcc(tag: &str, main: &str, parts: &[&str]) {
    each(tag, main, |compiler, _, ran| {
        let clang = compiler.name == "clang";
        refused(ran, if clang { &["image: does not compile"] } else { parts });
    });
}

/// The right twin of `main` is published and keeps its value. If its text changes, the
/// record of its reader has that.
fn twin(tag: &str, main: &str, value: i32, text_changes: bool) {
    let main = main.replace(SECOND, "");
    let texts: &[_] = if text_changes { &[("legacy::one()", "acme::one()")] } else { &[] };
    published_with(&format!("{tag}-twin"), &main, value, texts);
}

/// `main` is published and keeps its value, and these are the texts that changed.
fn published_with(tag: &str, main: &str, value: i32, texts: &[(&str, &str)]) {
    published_beside(tag, PRESENT, main, value, texts);
}

/// The same with `dep` for the header.
fn published_beside(tag: &str, dep: &str, main: &str, value: i32, texts: &[(&str, &str)]) {
    each_with(tag, dep, main, |compiler, standard, ran| {
        ran.published(compiler, standard, [value, value]);
        assert_eq!(changed_texts(ran), texts, "{}", ran.at);
    });
}

/// The texts of the one reader that is published, before and after.
fn changed_texts(ran: &Ran) -> Vec<(&str, &str)> {
    let [reader] = rows(&ran.summary, "emitted") else { panic!("{}: {}", ran.at, ran.said) };
    let listed = listed_texts(&ran.summary);
    let said = fs::read_to_string(ran.root.join("stdout")).unwrap();
    let line =
        format!("accepted {} changed text(s) of printed macro arguments in 1 r", listed.len());
    assert_eq!(said.contains(&line), !listed.is_empty(), "{}: {said}", ran.at);
    for row in rows(reader, "texts") {
        // The argument has a qualified name. Its first two tokens that touch may be in
        // a macro without one.
        let named = rows(row, "arguments").iter().any(|place| {
            let text = fs::read_to_string(get_str(place, "file").unwrap()).unwrap();
            let text: Vec<_> = text.lines().collect();
            lines_of(place).iter().any(|line| text[line - 1].contains("::"))
        });
        assert!(named, "{}: {row:?}", ran.at);
    }
    let text = |row, key| get_str(row, key).unwrap();
    rows(reader, "texts").iter().map(|row| (text(row, "before"), text(row, "after"))).collect()
}

/// WP-713 §9: the changed texts of all readers that the comparison accepted, before
/// and after. The run counts them, and each has the place of an argument that is
/// printed.
pub(super) fn listed_texts(summary: &Value) -> Vec<(&str, &str)> {
    let readers = rows(summary, "emitted").iter();
    let equal = readers.filter(|reader| get_str(reader, "result") == Some("equal"));
    let listed = equal.flat_map(|reader| rows(reader, "texts")).map(|row| {
        let places = rows(row, "arguments");
        assert!(!places.is_empty(), "{row:?}");
        assert!(places.iter().all(|place| !lines_of(place).is_empty()), "{row:?}");
        (get_str(row, "before").unwrap(), get_str(row, "after").unwrap())
    });
    let listed: Vec<_> = listed.collect();
    let count = get_field(summary, "emitted_readers").and_then(|n| get_u64(n, "printed_texts"));
    assert_eq!(count, Some(listed.len() as u64));
    listed
}

/// The lines of one file in `arguments`.
fn lines_of(place: &Value) -> Vec<usize> {
    let lines = rows(place, "lines").iter();
    lines.map(|line| usize::try_from(line.as_u64().unwrap()).unwrap()).collect()
}

/// WP-713 §9: where the argument of each accepted text is. Verify accepts by the
/// function, so in one that prints two arguments both texts have both lines. A line
/// of the output counts the texts.
#[test]
fn wp893_the_report_lists_each_accepted_text_with_its_lines() {
    let main = "const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
namespace legacy { inline int one() { return 1; } inline int two() { return 2; }
inline int four() { return 4; } }
__attribute__((noinline)) int both() {
  return SAID(legacy::one()) +
    SAID(legacy::two());
}
int main() { return SAID(legacy::four()) + both(); }
";
    each("listed", main, |compiler, standard, ran| {
        ran.published(compiler, standard, [7; 2]);
        let [reader] = rows(&ran.summary, "emitted") else { panic!("{}: {}", ran.at, ran.said) };
        let mut listed: Vec<_> = rows(reader, "texts")
            .iter()
            .map(|row| {
                let [place] = rows(row, "arguments") else { panic!("{row:?}") };
                assert!(get_str(place, "file").unwrap().ends_with("/src/m.cpp"), "{place:?}");
                (get_str(row, "before").unwrap(), lines_of(place))
            })
            .collect();
        listed.sort_unstable();
        // The file begins with an include.
        let of = [("four", vec![11]), ("one", vec![8, 9]), ("two", vec![8, 9])];
        let of = of.map(|(name, lines)| (format!("legacy::{name}()"), lines));
        let of: Vec<_> = of.iter().map(|(text, lines)| (&**text, lines.clone())).collect();
        assert_eq!(listed, of, "{}", ran.at);
        assert_eq!(changed_texts(ran).len(), 3, "{}", ran.at);
    });
}

/// Refuses the wrong image of a program with [`SECOND`] for the condition `open`
/// where the other overload is inlined, and for the call where it is not.
fn refused_with_gcc_for(tag: &str, main: &str, open: &str) {
    each(tag, main, |compiler, _, ran| {
        let part = match (compiler.name, ran.at.contains("-O0")) {
            ("clang", _) => "image: does not compile",
            (_, true) => "which",
            (_, false) => open,
        };
        refused(ran, &[part]);
        let why = get_str(&rows(&ran.summary, "unconfirmed")[0], "reason").unwrap();
        assert!(part != open || why.ends_with(open), "{}: {why}", ran.at);
    });
}

/// Refuses a wrong program that clang compiles. In the image the range-based
/// `for` of the generic lambda, which stays, finds the other `operator!=`:
/// `second` runs there and not `first`. Both are inlined, so the code shows
/// only what they do. No record shows it.
fn refused_with_clang(tag: &str, [first, second]: [&str; 2], main: &str, part: &str) {
    let dep = format!(
        "#pragma once
inline const char *volatile last = \"\";
inline volatile int number;
namespace other {{
struct It {{ const int *p; }};
struct Any {{ It i; Any(It x) : i(x) {{}} }};
inline bool operator!=(It a, Any b) {{ {second}; return a.p != b.i.p; }}
inline It &operator++(It &a) {{ ++a.p; return a; }}
inline int operator*(It a) {{ return *a.p; }}
struct R {{
  int d[3] = {{1, 2, 4}};
  It begin() const {{ return {{d}}; }}
  It end() const {{ return {{d + 3}}; }}
}};
}}
namespace legacy {{
inline bool operator!=(other::It a, other::It b) {{ {first}; return a.p != b.p; }}
}}
"
    );
    let main = format!(
        "#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) {{ last = t; return v; }}
namespace legacy {{
inline constexpr auto sum = [](const auto &q) {{ int s = 0; for (int v : q) s += v; return s; }};
inline int one() {{ return 1; }}
int run() {{ return sum(other::R()); }}
}}
bool any(other::It a) {{ return a != other::Any(a); }}
int main() {{ {main} }}
"
    );
    let program = Program { tag, dep: &dep, main: &main };
    for standard in STANDARDS {
        // It is wrong: a run without ladders has no comparison.
        let ran = program.run_with(&clang(), standard, "", &["-O2"]);
        ran.published(&clang(), standard, [7, 50]);
        for mode in LADDERS {
            let ran = program.run_with(&clang(), standard, mode, &["-O2"]);
            refused_for(&ran, &[part]);
            // What is published then is not the refused move: the function that
            // the reason names stays, and the rest moves.
            assert!(ran.patch.is_empty() || mode == "--judged-control", "{}", ran.at);
            if !ran.patch.is_empty() {
                ran.published(&clang(), standard, [7, 7]);
            }
        }
    }
}

/// The three wrong programs below for clang.
#[test]
fn wp713_a_text_or_a_number_of_another_function_is_refused_with_clang() {
    let text = "int n = SAID(legacy::one()); legacy::run(); return last[0] == 's' ? 7 : 50 * n;";
    refused_with_clang("text-for", [r#"last = "seven""#, r#"last = "fifty""#], text, CHANGED);
    let literal = "legacy::run(); return last[0] == 'l' ? 7 : 50;";
    let texts = [r#"last = "legacy::one() was asked""#, r#"last = "acme::one() was asked""#];
    refused_with_clang("literal-for", texts, literal, CHANGED);
    let length = "SAID(legacy::one()); legacy::run(); return number == 13 ? 7 : 50;";
    let part = "the operand 13 became 11";
    refused_with_clang("length-for", ["number = 13", "number = 11"], length, part);
}

/// 7 before and 50 after. One text is the one that verify accepted, and the
/// other is another literal of the source.
#[test]
fn wp713_a_text_that_no_record_explains_is_refused() {
    let main = format!(
        "{SAID}{SPACE}{SECOND}inline const char *which(legacy::v1::S *) {{ return \"seven\"; }}
inline const char *which(void *) {{ return \"fifty\"; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct legacy::S *p = nullptr;
  int n = SAID(legacy::one());
  last = which(p);
  return last[0] == 's' ? 7 : 50 * n;
}}
"
    );
    refused_with_gcc("text", &main, &["which", CHANGED]);
    twin("text", &main, 7, true);
}

/// WP-883: 7 before and 50 after. Verify accepted the pair of the text that `SAID`
/// makes, and the constant that changes in the code is another literal with the
/// same two texts.
#[test]
fn wp883_an_accepted_pair_does_not_explain_a_literal_that_reads_like_it() {
    let main = format!(
        "{SAID}{SPACE}{SECOND}inline const char *which(legacy::v1::S *) {{ return \"legacy::one()\"; }}
inline const char *which(void *) {{ return \"acme::one()\"; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct legacy::S *p = nullptr;
  int n = SAID(legacy::one());
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * n;
}}
"
    );
    refused_with_gcc_for("literal-pair", &main, NOT_PRINTED);
    // The literals read like the argument with the space.
    let spaced = main
        .replace("\"legacy::one()\"", "\"legacy ::one()\"")
        .replace("\"acme::one()\"", "\"acme ::one()\"");
    refused_with_gcc_for("literal-spaced", &spaced, NO_PAIR);
    // In the body of a macro the image writes `::acme::one()`.
    let second = "#define PRINT(x) SAID(x)
#define ONE legacy::one()
__attribute__((noinline)) int two() { return PRINT(ONE) + SAID(0); }
int main() {";
    let two = main.replace("int main() {", second).replace("50 * n", "50 * n * two()");
    refused_with_gcc_for("literal-two-ways", &two, TWO_WAYS);
}

/// WP-883: 7 before and 50 after. The constant of the image is a printed argument
/// that verify accepted, written with `::acme::`. The constant of the source at
/// that place is a literal that reads like the argument before the move, so a
/// second image that prints another text shows nothing of it.
#[test]
fn wp883_a_printed_argument_does_not_explain_the_literal_it_stands_for() {
    let main = format!(
        "const char *volatile last;
#define TEXT(x) text(#x, (x))
inline const char *text(const char *t, int) {{ return t; }}
{SPACE}{SECOND}namespace other {{ using namespace legacy;
inline const char *which(legacy::v1::S *) {{ return \"one()\"; }}
inline const char *which(void *) {{ return TEXT(one()); }}
const char *any(void *p) {{ return which(p); }}
}}
int main() {{
  struct legacy::S *p = nullptr;
  last = other::which(p);
  return last[0] == 'o' ? 7 : 50;
}}
"
    );
    refused_with_gcc_for("printed-for-literal", &main, ONE_SIDE);
}

/// 7 before and 50 after. Both are literals of the source, and the second reads
/// like the first with the name moved.
#[test]
fn wp713_a_text_that_only_looks_renamed_is_refused() {
    let main = format!(
        "const char *volatile last;
{SPACE}{SECOND}inline const char *which(legacy::v1::S *) {{ return \"legacy::one() was asked\"; }}
inline const char *which(void *) {{ return \"acme::one() was asked\"; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}}
"
    );
    refused_with_gcc("literal", &main, &["which", CHANGED]);
    twin("literal", &main, 7, false);
}

/// 13 before and 11 after: by chance the lengths of `legacy::one()` and of
/// `acme::one()`, which is a text that changes beside it.
#[test]
fn wp713_a_number_that_is_the_length_of_a_text_is_refused() {
    let main = format!(
        "{SAID}{SPACE}{SECOND}inline int which(legacy::v1::S *) {{ return 13; }}
inline int which(void *) {{ return 11; }}
int any(void *p) {{ return which(p); }}
int main() {{ struct legacy::S *p = nullptr; SAID(legacy::one()); return which(p); }}
"
    );
    refused_with_gcc("length", &main, &["the operand 13 became 11", "which"]);
    twin("length", &main, 13, true);
}

/// 7 before and 50 after, for the program reads the name of a type. It follows
/// the rename, so the image is published, and the name is listed.
#[test]
fn wp713_the_name_of_a_type_that_a_program_reads_is_listed() {
    let program = |read: &str| {
        format!(
            "namespace std {{
struct type_info {{
  virtual ~type_info();
  const char *name() const {{ return text; }}
  const char *text;
}};
}}
namespace legacy {{ struct S {{ int v; }}; }}
int main() {{ volatile int one = 1; return {read} ? 7 : 50; }}
"
        )
    };
    let listed = |ran: &Ran| -> Vec<[String; 2]> {
        let [reader] = rows(&ran.summary, "emitted") else { panic!("{}", ran.said) };
        let pair = |v: &Value| ["before", "after"].map(|k| get_str(v, k).unwrap().to_owned());
        rows(reader, "type_names").iter().map(pair).collect()
    };
    let name = program("typeid(legacy::S).name()[one] == '6'");
    each("type-name", &name, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 50]);
        assert_eq!(listed(ran), [["N6legacy1SE", "N4acme1SE"].map(str::to_owned)], "{}", ran.at);
    });
    let size = program("sizeof(legacy::S) == sizeof(int) && typeid(int).name()[one - 1] == 'i'");
    each("no-type-name", &size, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 7]);
        assert!(listed(ran).is_empty(), "{}: {}", ran.at, ran.said);
    });
}

/// A text that changes in `main` and in a function of a namespace that does not
/// move.
#[test]
fn wp893_a_text_of_a_function_that_stays_is_published() {
    let main = format!(
        "{SAID}{SPACE}namespace other {{
__attribute__((noinline)) int f(int v) {{ return SAID(legacy::one()) + v; }}
__attribute__((noinline)) int g(int v) {{ return v; }}
}}
int main() {{ return other::f(4) + other::g(1) + SAID(legacy::one()); }}
"
    );
    published_with("stays", &main, 7, &[("legacy::one()", "acme::one()")]);
}

/// WP-893: the argument goes through a second macro, the first tokens that touch are
/// in the body of a third, and the name is in the body of a fourth.
#[test]
fn wp893_a_text_of_an_argument_from_other_macros_is_published() {
    let main = format!(
        "{SAID}{SPACE}#define E(x) SAID(x)
#define SUM 1+2
#define ONE legacy::one()
int main() {{ return E(SUM + legacy::one()) + E(ONE) + E(SUM + 0) - 1; }}
"
    );
    let texts = [("1+2 + legacy::one()", "1+2 + acme::one()"), ("legacy::one()", "::acme::one()")];
    each("hops", &main, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 7]);
        let found: BTreeSet<_> = changed_texts(ran).into_iter().collect();
        assert_eq!(found, texts.into(), "{}", ran.at);
    });
}

/// WP-893: a literal beside the printed argument reads like it. It keeps its text, and
/// the compiler has one constant for both in the source and two in the image.
#[test]
fn wp893_a_literal_beside_its_printed_twin_keeps_its_text() {
    let main = format!(
        "{SAID}{SPACE}const char *volatile kept;
__attribute__((noinline)) void literal() {{ kept = \"legacy::one()\"; }}
int main() {{
  literal();
  int n = SAID(legacy::one());
  return kept[0] == 'l' ? 7 * n : 50;
}}
"
    );
    published_with("beside", &main, 7, &[("legacy::one()", "acme::one()")]);
}

/// WP-893, KNOWN LOSS: the printed argument is one token in the source, and there is no
/// place in it for a space.
#[test]
fn wp893_known_loss_an_argument_of_one_token() {
    let main = format!(
        "const char *volatile last;
#define NAME(x) name(#x, sizeof(x))
__attribute__((noinline)) static int name(const char *t, int v) {{ last = t; return v; }}
{SPACE}{SECOND}namespace legacy {{ struct One {{ char c[7]; }}; }}
namespace other {{ using namespace legacy;
int f() {{ return NAME(One); }}
}}
int main() {{ return other::f(); }}
"
    );
    each("one-token", &main, |_, _, ran| refused(ran, &[NOT_PRINTED]));
}

/// What a test macro is given in real code: both arguments are printed, and the value is
/// that of the comparison.
const EXPECT: &str = "const char *volatile last;
#define EXPECT_EQ_(a, b) check(#a, #b, (a) == (b))
__attribute__((noinline)) static int check(const char *a, const char *b, bool same) {
  last = b;
  last = a;
  return same ? 7 : 50;
}
";

/// WP-893, from real code: the argument of a test macro names a class that stays behind
/// in the old namespace. The code around it moves, so the image writes the whole path of
/// the class, in the middle of the printed text.
#[test]
fn wp893_an_expected_call_that_names_what_stays_is_published() {
    let dep = format!(
        "{PRESENT}namespace legacy {{ namespace dep {{
struct Key {{ const char *name; explicit Key(const char *n) : name(n) {{}} }};
}} }}
"
    );
    let main = format!(
        "{EXPECT}namespace legacy {{
struct X {{ int f(dep::Key key) const {{ return key.name[0]; }} }};
int run() {{ X x; return EXPECT_EQ_(x.f(dep::Key(\"k\")), 107); }}
}}
int main() {{ return legacy::run(); }}
"
    );
    // As the assembler reads them.
    let texts = [(r#"x.f(dep::Key(\"k\"))"#, r#"x.f(::legacy::dep::Key(\"k\"))"#)];
    published_beside("expect-key", &dep, &main, 7, &texts);
}

/// WP-893, from real code: the same with a member of a static member, once of a class
/// that stays and once of one that moves.
#[test]
fn wp893_an_expected_static_member_is_published() {
    let stubs = |space: &str| {
        format!(
            "namespace legacy {{ namespace {space} {{
struct Text {{ int n; int str() const {{ return n; }} }};
struct Stubs {{ static Text v; }};
inline Text Stubs::v{{3}};
}} }}
"
        )
    };
    let main = |call: &str| {
        format!(
            "{EXPECT}{}namespace legacy {{ int run() {{ return EXPECT_EQ_({call}, 3); }} }}
int main() {{ return legacy::run(); }}
",
            stubs("own")
        )
    };
    let dep = format!("{PRESENT}{}", stubs("ns"));
    let texts = [("ns::Stubs::v.str()", "::legacy::ns::Stubs::v.str()")];
    published_beside("expect-stays", &dep, &main("ns::Stubs::v.str()"), 7, &texts);
    let texts = [("legacy::own::Stubs::v.str()", "acme::own::Stubs::v.str()")];
    published_beside("expect-moves", &dep, &main("legacy::own::Stubs::v.str()"), 7, &texts);
}

/// WP-893, KNOWN LOSS: a right image. The compiler makes the text of the name of a
/// closure's type: g++ names the function around it, and clang its line and column. A
/// printed argument beside it does not explain that.
#[test]
fn wp893_known_loss_the_name_of_a_closure_in_a_text() {
    let main = format!(
        "{SAID}namespace other {{
template <class T> __attribute__((noinline)) int told(T f) {{ last = __PRETTY_FUNCTION__; return f(); }}
}}
namespace legacy {{ inline int one() {{ return other::told([] {{ return 7; }}); }} }}
int main() {{ return SAID(legacy::one()); }}
"
    );
    each("closure", &main, |_, _, ran| refused(ran, &[NO_PAIR]));
}

/// WP-893, KNOWN WRONG: 7 before and 50 after, and the image is published. The program
/// picks one of four literals by the length of the printed text, and they read like that
/// text in the source and in the image, without the space and with it. So the constant
/// reacts on both sides, and no compile tells it from the printed argument.
#[test]
fn wp893_known_wrong_literals_that_follow_the_length_of_the_printed_text() {
    let main = "const char *volatile last;
inline const char *pick(unsigned long n) {
  return n == 13 ? \"legacy::one()\" : n == 14 ? \"legacy ::one()\"
    : n == 11 ? \"acme::one()\" : n == 12 ? \"acme ::one()\" : \"none\";
}
#define SAID(x) say(pick(__builtin_strlen(#x)), x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
namespace legacy { inline int one() { return 1; } }
int main() { int n = SAID(legacy::one()); return last[0] == 'l' ? 7 * n : 50 * n; }
";
    let program = Program { tag: "picked-by-length", dep: PRESENT, main };
    for compiler in compilers("literals that follow a length") {
        for standard in STANDARDS {
            for mode in LADDERS {
                let ran = program.run_with(&compiler, standard, mode, &["-O2"]);
                ran.published(&compiler, standard, [7, 50]);
                assert_eq!(changed_texts(&ran), [("legacy::one()", "acme::one()")], "{}", ran.at);
            }
        }
    }
}

/// WP-893, KNOWN WRONG: the same with the column of a call behind the printed argument.
#[test]
fn wp893_known_wrong_literals_that_follow_the_column_of_the_printed_text() {
    let main = "const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
namespace legacy { inline int one() { return 1; } }
inline const char *pick(int c) {
  return c == 44 ? \"legacy::one()\" : c == 45 ? \"legacy ::one()\"
    : c == 42 ? \"acme::one()\" : c == 43 ? \"acme ::one()\" : \"none\";
}
int main() {
  int n = SAID(legacy::one()); last = pick(__builtin_COLUMN());
  return last[0] == 'l' ? 7 * n : 50 * n;
}
";
    let program = Program { tag: "picked-by-column", dep: PRESENT, main };
    // g++ has no such function.
    for standard in STANDARDS {
        for mode in LADDERS {
            let ran = program.run_with(&clang(), standard, mode, &["-O2"]);
            ran.published(&clang(), standard, [7, 50]);
        }
    }
}

/// WP-893, KNOWN LOSS: the program sees the space in a column too. The move alone does
/// not reach the number that it makes of the column.
#[test]
fn wp893_known_loss_a_column_behind_a_printed_argument() {
    let main = format!(
        "{SAID}{SPACE}int f() {{ return SAID(legacy::one()) + __builtin_COLUMN() / 41; }}
int main() {{ return f() + 6; }}
"
    );
    let program = Program { tag: "column", dep: PRESENT, main: &main };
    // g++ has no such function.
    for (standard, level) in STANDARDS.into_iter().flat_map(|s| LEVELS.map(|level| (s, level))) {
        for mode in LADDERS {
            refused(&program.run_with(&clang(), standard, mode, &[level]), &[MORE]);
        }
    }
}

/// The text of an assertion names what moved.
#[test]
fn wp893_the_text_of_an_assertion_is_published() {
    let main = "const char *volatile last;
[[noreturn]] void fails(const char *);
#define CHECK(x) ((x) ? void() : fails(#x))
namespace legacy { inline int one() { return 1; } }
int main(int n, char **) { CHECK(legacy::one() == n); return 7; }
void fails(const char *text) { last = text; throw 1; }
";
    published_with("assertion", main, 7, &[("legacy::one() == n", "acme::one() == n")]);
}

/// KNOWN LOSS: a right image. The compiler makes the text of the name of a function, and
/// no argument is printed. The reason has the text before and after.
#[test]
fn wp713_known_loss_a_text_that_the_compiler_makes() {
    let main = "const char *volatile last;
namespace legacy { __attribute__((noinline)) int f() { last = __PRETTY_FUNCTION__; return 7; } }
int main() { return legacy::f(); }
";
    let reason =
        format!("a string constant changed, \"int legacy::f()\" -> \"int acme::f()\", {NO_PAIR}");
    let program = Program { tag: "function-name", dep: "", main };
    for compiler in compilers("a text that names what moved") {
        for standard in STANDARDS {
            let ran = program.run_with(&compiler, standard, "", &[]);
            ran.published(&compiler, standard, [7, 7]);
        }
    }
    each("function-name", main, |_, _, ran| refused(ran, &[&reason]));
}

/// 7 before and 50 after, in every mode without the comparison and in none with
/// it. `compilers` are those with which the image has the other value. `other`
/// has the first difference of each level, if it is not the text. Each object has a
/// section of its own then: on ARM g++ reaches all objects of a section from the
/// first one, and so `any` would differ too.
fn wrong_text(
    tag: &str,
    compilers: &[Compiler],
    (dep, main): (&str, &str),
    other: Option<[&str; 2]>,
) {
    let program = Program { tag, dep, main };
    for compiler in compilers {
        for standard in ["c++17", "c++20", "c++23"] {
            let ran = program.run_with(compiler, standard, "", &[]);
            ran.published(compiler, standard, [7, 50]);
            for (n, level) in LEVELS.into_iter().enumerate() {
                let part = other.map_or(CHANGED, |other| other[n]);
                let own = other.map(|_| "-fdata-sections");
                let flags: Vec<_> = [level].into_iter().chain(own).collect();
                for mode in LADDERS {
                    refused(&program.run_with(compiler, standard, mode, &flags), &[part]);
                }
            }
        }
    }
}

/// The image finds another `operator!=` in the range-based `for` of a generic
/// lambda that stays, while the program is compiled: `run()` is 7 before and
/// another number after.
const RANGE: &str = "#pragma once
namespace other {
struct It { const int *p; };
struct Any { It i; constexpr Any(It x) : i(x) {} };
inline constexpr bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }
inline constexpr It &operator++(It &a) { ++a.p; return a; }
inline constexpr int operator*(It a) { return *a.p; }
struct R {
  int d[3] = {1, 2, 4};
  constexpr It begin() const { return {d}; }
  constexpr It end() const { return {d + 3}; }
};
}
namespace legacy { inline constexpr bool operator!=(other::It a, other::It b) { return a.p != b.p; } }
";
const SUMMED: &str = "namespace legacy {
inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };
inline constexpr int one() { return 1; }
constexpr int run() { constexpr other::R r; return sum(r); }
}
bool any(other::It a) { return a != other::Any(a); }
";

/// The text that a macro makes changes in a branch that is never taken. The
/// one that changes in the output is another literal of the same function,
/// which no rename changes.
#[test]
fn wp713_a_text_that_is_never_emitted_does_not_explain_another() {
    let main = format!(
        "{SAID}{SUMMED}int main() {{
  if (false) SAID(legacy::one());
  const char *w;
  if constexpr (legacy::run() == 7) w = \"legacy::one()\"; else w = \"acme::one()\";
  last = w;
  return last[0] == 'l' ? 7 : 50;
}}
"
    );
    wrong_text("dead", &[clang()], (RANGE, &main), None);
}

/// The text of a macro and a literal that no rename changes are two arguments
/// of one call. They read alike, and the code takes their address once.
#[test]
fn wp713_a_text_does_not_explain_another_with_the_same_address() {
    let main = format!(
        "{SAID}{SUMMED}#define TWO(x, y) two(#x, y) * x
__attribute__((noinline)) static int two(const char *a, const char *b) {{
  last = b;
  return a[0] == b[0];
}}
int main() {{
  constexpr const char *w = legacy::run() == 7 ? \"legacy::one()\" : \"acme::one()\";
  TWO(legacy::one(), w);
  return last[0] == 'l' ? 7 : 50;
}}
"
    );
    wrong_text("shared", &[clang()], (RANGE, &main), None);
}

/// Two objects of the program whose names hold one that g++ gives to the text
/// that it makes of the name of a function.
#[test]
fn wp713_a_text_is_not_explained_by_the_name_of_its_object() {
    let main = format!(
        "const char *volatile last;
{SPACE}{SECOND}static const char a__PRETTY_FUNCTION__[] = \"legacy::one() asked\";
static const char b__PRETTY_FUNCTION__[] = \"acme::one() asked\";
inline const char *which(legacy::v1::S *) {{ return a__PRETTY_FUNCTION__; }}
inline const char *which(void *) {{ return b__PRETTY_FUNCTION__; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}}
"
    );
    let gccs = gccs("a text with a name like that of the compiler");
    // `call` on x86-64, `bl` on ARM.
    let call = " _Z5whichPN6legacy2v11SE` became `";
    let object = "_ZL20b__PRETTY_FUNCTION__";
    wrong_text("object-name", &gccs, ("", &main), Some([call, object]));
}

/// §3: the characters with which the comparison marks a text, in an ordinary
/// literal. A compiler writes them as escapes, and the right image is published.
#[test]
fn wp713_a_text_with_the_marks_of_the_comparison_is_published() {
    let main = r#"const char *volatile last;
namespace legacy { __attribute__((noinline)) int f() { last = "\1\2\3"; return 7; } }
int main() { int n = legacy::f(); return last[0] == 1 && last[1] == 2 && last[2] == 3 ? n : 50; }
"#;
    each("marks", main, |compiler, standard, ran| ran.published(compiler, standard, [7, 7]));
}

/// No rule touches `other::g`, whose assembler name is the one that
/// `legacy::f` gets: the call would reach the other function.
#[test]
fn wp713_a_given_name_that_a_mover_gets_is_refused() {
    let main = "namespace legacy { __attribute__((noinline)) int f(int v) { return v; } }
namespace other { int g(int) __asm__(\"_ZN4acme1fEi\"); }
int main(int n, char **) { return n > 9 ? other::g(n) : legacy::f(7); }
";
    each("given", main, |_, _, ran| {
        assert_eq!(ran.patch, "", "{}", ran.at);
    });
    let twin = main.replace("_ZN4acme1fEi", "_ZN4acme1gEi");
    each("given-twin", &twin, |compiler, standard, ran| {
        assert_ne!(ran.patch, "", "{} {standard}: {}", compiler.name, ran.said);
    });
}

mod zz_one_literal;
