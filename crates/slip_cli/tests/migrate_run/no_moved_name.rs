//! A reader that verify leaves to the compiled code and for which the compiler
//! emits nothing that is written with a moved name
//! (`spec/landed/migrate/WP-907.md`).

use slip_model::verdict::FindingKind::{self, DerivedChanged, DerivedIndeterminate};

use super::changed_callee::FOUND;
use super::could_find_rows::judged;
use super::emitted_images::{Compiler, Ran, clang};
use super::emitted_texts::listed_texts;
use super::equal_undecided::{
    CAN, Case, ENGINE, LADDERS, NOT_CLOSED, OTHER, VALUES, asking, compilers, dep, left_open,
    moved, value,
};
use super::wp463_ladders::rows;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const CLOSED: &str = "--closed-world";

/// How the refusal for one row of `kind` begins, up to the row's name.
fn barred(kind: &str) -> String {
    format!(
        "the compiler emits nothing that is written with a moved name, and 1 row(s) differ in \
         more than the sets of lookups: {kind} `"
    )
}

/// A function that moves in is one more that the `<=` of the assertion could
/// find. No code comes of any of it.
const LIB: &str = "#pragma once
namespace legacy { struct Y {}; bool operator<=(Y,Y); }
";
const DECLARATIONS: &str = "#include \"dep/lib.h\"
namespace legacy { struct X {}; bool operator<=(X, X); }
namespace legacy {
template<unsigned N, class T> struct S {
  static_assert(N <= T(~0U), \"small\");
  enum { size = N };
};
}
static_assert(legacy::S<1, unsigned>::size == 1);
";

fn assertion(tag: &str) -> Case {
    let main = format!("{DECLARATIONS}int main() {{ return 0; }}\n");
    Case::new(tag, &[("dep/lib.h", LIB), ("m.cpp", &main)])
}

/// What the summary says of `file`, a reader that only the comparison decides.
fn undecided<'a>(ran: &'a Ran, file: &str) -> &'a Value {
    let of = |row: &&Value| get_str(row, "main").unwrap().ends_with(file);
    let row = rows(&ran.summary, "emitted").iter().find(of);
    row.and_then(|row| get_field(row, "undecided")).unwrap_or_else(|| panic!("{}", ran.said))
}

/// The accepted readers without a moved name are `files`, in the summary and
/// in the output. They are part of those that the comparison decides.
fn unnamed(ran: &Ran, files: &[&str]) {
    let counts = get_field(&ran.summary, "emitted_readers").unwrap();
    let count = |name| get_u64(counts, name).unwrap();
    assert_eq!(count("no_moved_name"), files.len() as u64, "{}: {counts:?}", ran.at);
    assert!(count("decided_by_compiler") >= count("no_moved_name"), "{}: {counts:?}", ran.at);
    let sum = ["decided_by_records", "accepted_undecided", "refused"].map(count);
    assert_eq!(sum.iter().sum::<u64>(), count("readers"), "{}: {counts:?}", ran.at);
    let src = ran.root.join("src");
    let mains: Vec<_> = files.iter().map(|f| src.join(f).display().to_string()).collect();
    assert_eq!(strs(counts, "no_moved_name_readers"), mains, "{}", ran.at);
    let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
    let said: Vec<_> = stdout.lines().filter(|l| l.contains("no moved name")).collect();
    let mut want = Vec::new();
    if !mains.is_empty() {
        want.push(format!(
            "accepted by equal code that holds no moved name: {} reader(s)",
            mains.len()
        ));
        want.extend(mains.iter().map(|main| format!("no moved name is emitted: {main}")));
    }
    assert_eq!(said, want, "{}", ran.at);
    for file in files {
        let said = undecided(ran, file);
        assert_eq!(get_field(said, "accepted"), Some(&Value::Bool(true)), "{}", ran.at);
        assert_eq!(get_u64(said, "moved"), Some(0), "{}: {said:?}", ran.at);
        assert!(get_u64(said, "image_files").unwrap() > 0, "{}: {said:?}", ran.at);
    }
}

/// Nothing is published, and no reader is accepted for equal code. The report
/// of the engine says `why`. A ladder run ends with an image that changes
/// nothing here, and its report has no refused reader.
fn stays_refused(ran: &Ran, mode: &str, why: &str) {
    assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
    assert_eq!(get_str(&ran.summary, "stop_reason"), Some("base_verified"), "{}", ran.at);
    unnamed(ran, &[]);
    if mode == ENGINE {
        left_open(ran, why);
    } else {
        assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}: {}", ran.at, ran.said);
    }
}

/// Nothing is published beside a moved name either: `count` rows and keys are of
/// something that a template found and that may differ (`WP-908.md` §1), and the
/// derived rows are of `kinds`.
fn found_beside(ran: &Ran, mode: &str, count: u64, kinds: &[FindingKind]) {
    stays_refused(ran, mode, &format!("{FOUND}{count} row(s) of verify"));
    let (counters, findings) = judged(ran, "/m.cpp");
    assert_eq!(counters.get("found_differs"), Some(&count), "{}: {counters:?}", ran.at);
    let derived = findings.iter().map(|(kind, _)| *kind);
    let mut derived: Vec<_> =
        derived.filter(|k| [DerivedChanged, DerivedIndeterminate].contains(k)).collect();
    derived.dedup();
    assert_eq!(derived, kinds, "{}: {findings:?}", ran.at);
}

/// Runs `check` for each standard and mode with each compiler of
/// [`compilers`].
fn each(mut check: impl FnMut(&Compiler, &str, &str)) {
    for compiler in compilers() {
        for standard in STANDARDS {
            for mode in [ENGINE, LADDERS] {
                check(&compiler, standard, mode);
            }
        }
    }
}

/// §1: every instantiation is what it was and the code is equal, so all three
/// declarations move.
#[test]
fn wp907_an_assertion_whose_candidates_moved_is_published() {
    each(|compiler, standard, mode| {
        let ran = assertion("assertion").run(compiler, standard, &[mode, CLOSED]);
        moved(&ran, compiler, standard, [0, 0]);
        unnamed(&ran, &["m.cpp"]);
        let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
        assert!(stdout.contains(" 3 movers, 0 stayers,"), "{}: {stdout}", ran.at);
        let said = undecided(&ran, "/m.cpp");
        let mut listed: Vec<_> =
            rows(said, "differing").iter().map(|row| get_str(row, "row").unwrap()).collect();
        listed.sort_unstable();
        assert_eq!(listed, ["changed", "removed+added"], "{}", ran.at);
    });
}

/// §1: without a closed world, without a comparison, and where a row is to be
/// wholly in compiled code, the reader stays refused as one with a moved name.
#[test]
fn wp907_stays_refused_without_the_comparison_in_a_closed_world() {
    let _back_out = back_out::back_out();
    let absent = Compiler { path: "/nowhere/bin/clang++-19".into(), ..clang() };
    let missing = format!("--allow-not-compiled={}", absent.path.display());
    each(|compiler, standard, mode| {
        let run = |compiler, options: &[&str]| {
            assertion("refused").run(compiler, standard, &[&[mode], options].concat())
        };
        stays_refused(&run(compiler, &[]), mode, NOT_CLOSED);
        let unseen = "--hold-unseen-rows: 2 row(s) that differ are not wholly in code";
        stays_refused(&run(compiler, &[CLOSED, "--hold-unseen-rows"]), mode, unseen);
        if compiler.name == "clang" {
            let ran = run(compiler, &[CLOSED, "--records-only"]);
            assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
            let counts = get_field(&ran.summary, "emitted_readers").unwrap();
            let of_compiler = ["decided_by_compiler", "no_moved_name"].map(|n| get_u64(counts, n));
            assert_eq!(of_compiler, [Some(0), None], "{}: {counts:?}", ran.at);
            stays_refused(&run(&absent, &[CLOSED, &missing]), mode, "is not on this machine");
        }
    });
}

/// §1: a value that the move changes is in the code, whether or not that code
/// holds a moved name. Clang does not change it.
#[test]
fn wp907_a_value_that_the_compiler_changes_is_refused() {
    let _back_out = back_out::back_out();
    let rest = "int main() { char a[ASK]; return sizeof a; }\n";
    each(|compiler, standard, mode| {
        let case = asking("unnamed-value", "k", "", VALUES, rest);
        let ran = case.run(compiler, standard, &[mode, CLOSED]);
        if compiler.name == "clang" {
            moved(&ran, compiler, standard, [7, 7]);
            unnamed(&ran, &["m.cpp"]);
        } else {
            left_open(&ran, OTHER);
            unnamed(&ran, &[]);
        }
    });
}

/// The policy of the programs below: the classes stay.
const STAYS: &str = "stay legacy::S\n";
const BOTH_STAY: &str = "stay legacy::S\nstay legacy::R\n";
/// `<=` calls another operator after the move.
const CALLEE: &str = "N <= T(~0U)";
/// The front end leaves the operands of an assertion on such a call undecided.
const LAMBDA: &str = "[](auto) { return true; }(0)";
const SIZE: &str = "static_assert(legacy::S<1, acme::X>::size == 1, \"\");";

/// The template operator moves to the class that `CALLEE` compares with, and
/// argument-dependent lookup finds it there. Both operators say `true`. In
/// `classes` stand `CALLEE` and `LAMBDA` for their texts; `rest` follows the
/// operator, and `main` returns `value`.
fn callee_in(tag: &str, (policy, classes): (&'static str, &str), rest: &str, value: &str) -> Case {
    let dep = "#pragma once
namespace acme { struct X { constexpr explicit X(unsigned) {} }; constexpr bool operator<=(long, X) { return true; } }
";
    let classes = classes.replace("CALLEE", CALLEE).replace("LAMBDA", LAMBDA);
    let main = format!(
        "#include \"dep/lib.h\"
namespace legacy {{
{classes}
}}
namespace legacy {{ template<class T> constexpr bool operator<=(unsigned, T) {{ return true; }} }}
{rest}
int main() {{ return {value}; }}
"
    );
    Case::with_policy(tag, policy, &[("dep/lib.h", dep), ("m.cpp", &main)])
}

/// The call in an assertion of the class.
const CALLS: &str = "template<unsigned N, class T> struct S {
  static_assert(CALLEE, \"small\");
  enum { size = N };
};";

/// §1 rule 1: the record says that another function is called, and no code
/// shows it.
#[test]
fn wp907_another_callee_in_an_assertion_stays_refused() {
    let _back_out = back_out::back_out();
    each(|compiler, standard, mode| {
        let ran =
            callee_in("callee", (STAYS, CALLS), SIZE, "0").run(compiler, standard, &[mode, CLOSED]);
        stays_refused(&ran, mode, &format!("{}legacy::S<1, acme::X>", barred("derived_changed")));
    });
}

/// §1 rule 1: the front end gives one row for the operands of all assertions of
/// a class definition. The call of a lambda in one of them leaves the row
/// undecided, and the other function that another one calls does not show. An
/// undecided row bars the reader as the decided one does.
#[test]
fn wp907_a_lambda_beside_another_callee_in_an_assertion_stays_refused() {
    let _back_out = back_out::back_out();
    let row = barred("derived_indeterminate") + "legacy::S<1, acme::X>::<definition>::<operands>`";
    for (tag, lambda) in [("generic", LAMBDA), ("plain", "[](int) { return true; }(0)")] {
        let class = format!(
            "template<unsigned N, class T> struct S {{
  static_assert(CALLEE, \"small\");
  static_assert({lambda}, \"\");
  enum {{ size = N }};
}};"
        );
        each(|compiler, standard, mode| {
            let case = callee_in(&format!("beside-{tag}"), (STAYS, &class), SIZE, "0");
            stays_refused(&case.run(compiler, standard, &[mode, CLOSED]), mode, &row);
        });
    }
}

const SMALL: &str = "static_assert(CALLEE, \"\");";
const ASKS: &str = "static_assert(LAMBDA, \"\");";
/// These use an initializer of `b` and the `noexcept` of `f`.
const INIT: &str = "static_assert(legacy::S<1, acme::X>{}.b, \"\");";
const NOEXCEPT: &str = "static_assert(noexcept(legacy::S<1, acme::X>{}.f()), \"\");";
const OPERANDS: &str = "::<definition>::<operands>";
const DECIDED: &str = "derived_changed";
const OPEN: &str = "derived_indeterminate";

fn class(body: &str) -> String {
    format!("template<unsigned N, class T> struct S {{ {body} enum {{ size = N }}; }};")
}

/// `S` with `body`, used by `rest`, calls another function after the move. Its row
/// `row`, of `kind`, bars the reader.
fn hides_nothing(programs: &[(&str, String, &str, &str, &str)]) {
    for (tag, body, rest, kind, row) in programs {
        let row = format!("{}legacy::S<1, acme::X>{row}`", barred(kind));
        each(|compiler, standard, mode| {
            let case = callee_in(&format!("place-{tag}"), (STAYS, &class(body)), rest, "0");
            stays_refused(&case.run(compiler, standard, &[mode, CLOSED]), mode, &row);
        });
    }
}

/// §1 rule 1: a lambda elsewhere in the class has a row of its own, and the
/// decided row of the assertion shows the other function.
#[test]
fn wp907_a_lambda_outside_of_the_assertions_hides_no_other_callee() {
    let _back_out = back_out::back_out();
    let with = |member: &str| format!("{SMALL} {member}");
    hides_nothing(&[
        ("initializer", with("bool b = LAMBDA;"), INIT, DECIDED, OPERANDS),
        ("noexcept", with("void f() noexcept(LAMBDA);"), NOEXCEPT, DECIDED, OPERANDS),
        ("enumerator", with("enum { u = LAMBDA };"), SIZE, DECIDED, OPERANDS),
    ]);
}

/// The same with the lambda in the assertion and the call elsewhere.
#[test]
fn wp907_another_callee_outside_of_the_assertions_stays_refused() {
    let _back_out = back_out::back_out();
    let with = |member: &str| format!("{ASKS} {member}");
    let except = "::f()::<exception_spec>::<operands>";
    hides_nothing(&[
        ("calls-enumerator", with("enum { c = CALLEE };"), SIZE, DECIDED, "::c"),
        ("calls-bound", with("char a[CALLEE ? 1 : 2];"), SIZE, DECIDED, "::a::<operands>"),
        ("calls-init", with("bool b = CALLEE;"), INIT, DECIDED, "::b::<default_argument 0>"),
        ("calls-noexcept", with("void f() noexcept(CALLEE);"), NOEXCEPT, DECIDED, except),
    ]);
}

/// The same with both in one enumerator and in one `noexcept`, whose row the
/// lambda leaves undecided.
#[test]
fn wp907_a_lambda_beside_another_callee_in_one_expression_stays_refused() {
    let _back_out = back_out::back_out();
    let except = "::f()::<exception_spec>::<operands>";
    let both = "void f() noexcept((CALLEE) && LAMBDA);".to_owned();
    hides_nothing(&[
        ("one-enumerator", "enum { c = (CALLEE) && LAMBDA };".to_owned(), SIZE, OPEN, "::c"),
        ("one-noexcept", both, NOEXCEPT, OPEN, except),
    ]);
}

/// §1 rule 1: each of two classes, the first of which names the second, has a row
/// for its own assertions.
#[test]
fn wp907_a_lambda_in_another_class_hides_no_other_callee() {
    let _back_out = back_out::back_out();
    for (tag, of_r, of_s, kind, name) in [
        ("second-asks", ASKS, SMALL, DECIDED, "S"),
        ("second-calls", SMALL, ASKS, DECIDED, "R"),
        ("both-ask", ASKS, &*format!("{SMALL} {ASKS}"), OPEN, "S"),
    ] {
        let first = class(&format!("static_assert(R<N, T>::ok == 1, \"\"); {of_s}"));
        let classes = format!(
            "template<unsigned N, class T> struct R {{ {of_r} enum {{ ok = 1 }}; }};\n{first}"
        );
        let row = format!("{}legacy::{name}<1, acme::X>{OPERANDS}`", barred(kind));
        each(|compiler, standard, mode| {
            let case = callee_in(&format!("classes-{tag}"), (BOTH_STAY, &classes), SIZE, "0");
            stays_refused(&case.run(compiler, standard, &[mode, CLOSED]), mode, &row);
        });
    }
}

/// §1: an initializer or a `noexcept` that nothing instantiates calls neither
/// operator in either image, so no row differs. The image is right with the
/// moved operator deleted too, which nothing could call.
#[test]
fn wp907_a_call_that_no_instance_has_does_not_hold_the_reader() {
    for (tag, member) in [("init", "bool b = CALLEE;"), ("noexcept", "void f() noexcept(CALLEE);")]
    {
        let class = format!(
            "template<unsigned N, class T> struct S {{
  static_assert(LAMBDA, \"\");
  {member}
  enum {{ size = N }};
}};"
        );
        each(|compiler, standard, mode| {
            let case = callee_in(&format!("unused-{tag}"), (STAYS, &class), SIZE, "0");
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            let [_, image] = moved(&ran, compiler, standard, [0, 0]);
            unnamed(&ran, &["m.cpp"]);
            assert!(rows(undecided(&ran, "/m.cpp"), "differing").is_empty(), "{}", ran.at);
            let main = image.join("m.cpp");
            let text = fs::read_to_string(&main).unwrap();
            let deleted = text.replace("(unsigned, T) { return true; }", "(unsigned, T) = delete;");
            assert_ne!(deleted, text, "{}", ran.at);
            fs::write(&main, deleted).unwrap();
            assert_eq!(value(compiler, standard, &image, "-O0"), 0, "{}", ran.at);
        });
    }
}

/// §4, a known loss: the inner lambda is a template of its own in the
/// instantiated outer one, and the `<=` in it could find one function less
/// after the move. The outer one's row is undecided, so nothing says that only
/// this set differs. Both images call the built-in operator. Beside a moved name
/// the same is refused, by WP-908.
#[test]
fn wp907_known_loss_a_set_in_a_nested_generic_lambda() {
    let _back_out = back_out::back_out();
    let program = |tag: &str, more: &str, value: &str| {
        let main = format!(
            "#include \"dep/lib.h\"
namespace legacy {{ struct X {{}}; bool operator<=(X, X); {more}}}
namespace legacy {{
template<unsigned N> struct S {{
  static_assert([](auto x) {{ return [](auto y) {{ return y <= 5U; }}(x); }}(N), \"\");
  enum {{ size = N }};
}};
}}
static_assert(legacy::S<1>::size == 1, \"\");
int main() {{ return {value}; }}
"
        );
        Case::new(tag, &[("dep/lib.h", LIB), ("m.cpp", &main)])
    };
    each(|compiler, standard, mode| {
        let ran = program("nested", "", "0").run(compiler, standard, &[mode, CLOSED]);
        stays_refused(&ran, mode, &barred("derived_indeterminate"));
        let beside = program("nested-beside", "int emitted() { return 0; } ", "legacy::emitted()");
        let ran = beside.run(compiler, standard, &[mode, CLOSED]);
        found_beside(&ran, mode, 1, &[DerivedIndeterminate]);
        let src = ran.root.join("src");
        assert_eq!(value(compiler, standard, &src, "-O0"), 0, "{}", ran.at);
    });
}

/// §4: with an emitted function that moves beside it the same assertion calls the
/// other operator after the move, also where a lambda leaves the row undecided.
/// This rule does not ask there, and that was published until WP-908 asked.
#[test]
fn wp907_another_callee_beside_a_moved_name_is_refused() {
    let _back_out = back_out::back_out();
    let rest = format!("namespace legacy {{ int emitted() {{ return 0; }} }}\n{SIZE}");
    let asks = "static_assert(LAMBDA, \"\"); static_assert(CALLEE, \"small\");";
    let undecided_row = CALLS.replace("static_assert(CALLEE, \"small\");", asks);
    assert_ne!(undecided_row, CALLS);
    let programs = [
        ("callee-beside", CALLS, DerivedChanged),
        ("lambda-beside", &*undecided_row, DerivedIndeterminate),
    ];
    for (tag, class, kind) in programs {
        each(|compiler, standard, mode| {
            let case = callee_in(tag, (STAYS, class), &rest, "legacy::emitted()");
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            found_beside(&ran, mode, 3, &[kind]);
            let src = ran.root.join("src");
            assert_eq!(value(compiler, standard, &src, "-O0"), 0, "{}", ran.at);
        });
    }
}

/// §3: `m.cpp` reads the header and emits nothing of it. The value that GCC
/// changes is in the code of `u.cpp`, which refuses the image for it.
#[test]
fn wp907_the_reader_that_emits_the_difference_holds_the_image() {
    let _back_out = back_out::back_out();
    let can = CAN.replace("MOVED", "inline int g() { return 0; }");
    let can = can.replace("FIRST", "7").replace("SECOND", "50");
    let ask = "([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())";
    let header =
        format!("#pragma once\n{can}inline int size() {{ char a[{ask}]; return sizeof a; }}\n");
    let user = "#include \"own.h\"\nint user() { return size() + legacy::g(); }\n";
    let main = "#include \"own.h\"\nint user();\nint main() { return user(); }\n";
    let files = [("dep/dep.h", &*dep("k")), ("own.h", &*header), ("u.cpp", user), ("m.cpp", main)];
    each(|compiler, standard, mode| {
        let ran = Case::new("other-emits", &files).run(compiler, standard, &[mode, CLOSED]);
        if compiler.name == "clang" {
            moved(&ran, compiler, standard, [7, 7]);
            unnamed(&ran, &["m.cpp"]);
            return;
        }
        let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
        assert!(get_str(reader, "main").unwrap().ends_with("/u.cpp"), "{}", ran.said);
        assert!(get_str(reader, "reason").unwrap().contains(OTHER), "{}", ran.said);
        if ran.patch.is_empty() {
            let src = ran.root.join("src");
            assert_eq!(value(compiler, standard, &src, "-O0"), 7);
        } else {
            moved(&ran, compiler, standard, [7, 7]);
        }
    });
}

/// §1: a file of declarations has no code at all. It is accepted beside the
/// program, which reads nothing that changes.
#[test]
fn wp907_a_reader_that_emits_nothing_is_accepted() {
    let files =
        [("dep/lib.h", LIB), ("only.cpp", DECLARATIONS), ("m.cpp", "int main() { return 0; }\n")];
    each(|compiler, standard, mode| {
        let ran = Case::new("only", &files).run(compiler, standard, &[mode, CLOSED]);
        moved(&ran, compiler, standard, [0, 0]);
        unnamed(&ran, &["only.cpp"]);
    });
}

/// §1 rule 1: the front end leaves an assertion on the call of a generic lambda
/// undecided in both images. After the move the lambda calls the function that
/// moved. The condition holds for either, or the image would not parse, and only
/// the undecided row says that something differs.
#[test]
fn wp907_an_undecided_assertion_that_calls_another_function_is_refused() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once
namespace acme { struct OS {}; template <class T> constexpr int emit(T, long) { return 1; } }
";
    let own = "#pragma once
#include \"dep/w.h\"
namespace legacy { constexpr int emit(acme::OS, int) { return 2; } }
";
    let asks = "static_assert([](auto t) { return emit(t, 0); }(OS()) < 9, \"x\");";
    let main = "#include \"own.h\"\n#include \"dep/t.h\"\nint main() { return 0; }\n";
    for (tag, asks) in [("scope", asks.to_owned()), ("class", format!("struct I {{ {asks} }};"))] {
        let t = format!("#pragma once\n#include \"dep/w.h\"\nnamespace acme {{ {asks} }}\n");
        let files = [("dep/w.h", dep), ("dep/t.h", &*t), ("own.h", own), ("m.cpp", main)];
        each(|compiler, standard, mode| {
            let case = Case::new(&format!("lambda-{tag}"), &files);
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            stays_refused(&ran, mode, &barred("derived_indeterminate"));
        });
    }
}

/// The program of [`assertion`] that also prints the text of `shown`, with `more`
/// in the namespace that moves. It returns the length of the text.
fn printing(tag: &str, shown: &str, more: &str) -> Case {
    let main = format!(
        "{DECLARATIONS}int total;
void note(const char *s, int v) {{ while (*s) {{ total += 1; ++s; }} total += v - v; }}
#define SHOW(e) note(#e, (e))
namespace legacy {{ constexpr int K = S<1, unsigned>::size; {more}}}
int main() {{ SHOW({shown}); return total; }}
"
    );
    Case::new(tag, &[("dep/lib.h", LIB), ("m.cpp", &main)])
}

/// WP-925 §1: a changed text is not equal code, so without a moved name nothing
/// speaks for the reader. GCC emits the constant `K`, which has a moved name.
#[test]
fn wp925_a_changed_text_without_a_moved_name_is_refused() {
    let _back_out = back_out::back_out();
    let why = "the compiler emits nothing that is written with a moved name, and 1 text(s) in it \
               changed: `legacy::K == 1` to `acme::K == 1`";
    each(|compiler, standard, mode| {
        let ran = printing("text", "legacy::K == 1", "").run(compiler, standard, &[mode, CLOSED]);
        if compiler.name == "clang" {
            stays_refused(&ran, mode, why);
            let out = fs::read_to_string(ran.root.join("stdout")).unwrap();
            assert!(!out.contains("changed text(s)"), "{out}");
        } else {
            moved(&ran, compiler, standard, [14, 12]);
            unnamed(&ran, &[]);
            assert_eq!(listed_texts(&ran.summary), [("legacy::K == 1", "acme::K == 1")]);
        }
    });
}

/// WP-925 §1: the same program is published if the text does not change, and if a
/// function that moves is emitted beside the changed text.
#[test]
fn wp925_an_equal_text_and_a_text_beside_a_moved_name_are_published() {
    each(|compiler, standard, mode| {
        let run = |case: Case| case.run(compiler, standard, &[mode, CLOSED]);
        let ran = run(printing("same-text", "total == 0", ""));
        moved(&ran, compiler, standard, [10, 10]);
        unnamed(&ran, if compiler.name == "clang" { &["m.cpp"] } else { &[] });
        assert!(listed_texts(&ran.summary).is_empty(), "{}", ran.at);
        let ran = run(printing("text-beside", "legacy::K == 1", "int emitted() { return 0; } "));
        moved(&ran, compiler, standard, [14, 12]);
        unnamed(&ran, &[]);
        assert_eq!(listed_texts(&ran.summary), [("legacy::K == 1", "acme::K == 1")], "{}", ran.at);
    });
}
