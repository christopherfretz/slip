//! A candidate that a substitution tries and drops, and one that it selects (WP-937,
//! `spec/landed/verify/WP-937.md`).

use slip_model::verdict::FindingKind::{
    self, Changed, DerivedChanged, DerivedIndeterminate, SideEffectUnplaced,
};

use super::changed_callee::{FOUND, found_another};
use super::could_find_rows::{first_shard, judged};
use super::emitted_images::{Compiler, Ran, clang};
use super::equal_undecided::{
    Case, ENGINE, LADDERS, OTHER, compilers, decided_in, left_open, moved, value,
};
use super::*;

const CLOSED: &str = "--closed-world";
const STANDARDS: [&str; 2] = ["c++17", "c++23"];

/// The first printer whose `PrintValue` takes a `T`. Reduced from real code.
const PRINT: &str = "#pragma once
#include <ostream>
#include <utility>
struct StreamPrinter {
  static constexpr int value = 1;
  template <typename T, typename = decltype((void)(std::declval<std::ostream &>() << std::declval<const T &>()))>
  static void PrintValue(const T &value, std::ostream *os) { *os << value; }
};
struct FallbackPrinter {
  static constexpr int value = 2;
  template <typename T>
  static void PrintValue(const T &, std::ostream *) {}
};
template <typename T, typename E, typename Printer, typename... Printers>
struct FindFirstPrinter : FindFirstPrinter<T, E, Printers...> {};
template <typename T, typename Printer, typename... Printers>
struct FindFirstPrinter<T, decltype(Printer::PrintValue(std::declval<const T &>(), nullptr)), Printer, Printers...> {
  using type = Printer;
};
";
/// The same question in the return type: the account of the match is whole.
const IN_DEFAULT: &str = "template <typename T, typename = decltype((void)(std::declval<std::ostream &>() << std::declval<const T &>()))>
  static void PrintValue";
const IN_RETURN: &str = "template <typename T>
  static decltype((void)(std::declval<std::ostream &>() << std::declval<const T &>())) PrintValue";
/// A `<<` of the destination that takes another stream: found by the argument,
/// tried and dropped.
const FORWARDS: &str = "template <typename OStream, typename T>
std::enable_if_t<!std::is_reference_v<OStream> && std::is_base_of_v<raw, OStream>, OStream &&>
operator<<(OStream &&os, const T &) { return static_cast<OStream &&>(os); }";
/// `R` can be printed as a pointer, by the member of the stream.
const POINTER: &str = "const int *p; operator const int *() const { return p; }";

/// One that asks for a member of a class before it drops out. The class defines a
/// function that was only declared, and `sees` returns 1 if it is defined.
const INJECTS: &str = "struct Tag {};
constexpr int found(Tag);
template <class T> struct Inject { friend constexpr int found(Tag) { return 1; } static constexpr bool v = false; };
template <typename T> std::enable_if_t<Inject<T>::v, std::ostream &> operator<<(std::ostream &os, const T &);
template <class T, int = found(T{})> constexpr int sees(int) { return 1; }
template <class T> constexpr int sees(long) { return 0; }";

/// A `<<` for the stream itself, better for a moved type than the member.
const TAKES: &str =
    "template <typename T> std::ostream &operator<<(std::ostream &os, const T &) { return os; }";
const TAKES_AND_RETURNS_ANOTHER: &str = "struct Else { char c; };
template <typename T> Else operator<<(std::ostream &, const T &) { return {}; }";
/// The printer that is selected, 1 or 2, and 1.
const SELECTED: &str = "Printer::value + legacy::one()";
/// The same, less 1 if `<<` does not return the stream.
const RETURNED: &str = "Printer::value + 0 * legacy::one() + int(sizeof(std::declval<std::ostream &>() << std::declval<const legacy::R &>()) == sizeof(std::ostream))";

const PRINTS: &str = "StreamPrinter::PrintValue<legacy::R, void>(const legacy::R &, std::basic_ostream<char> *)::<operands>";
const DEDUCES: &str = "bindings in deduction of template <class, class> void StreamPrinter::PrintValue(const type-parameter-0-0 &, std::basic_ostream<char> *)<legacy::R>";
const CLASS: &str = "FindFirstPrinter<legacy::R, void, StreamPrinter, FallbackPrinter>";

/// A program that returns `value`: `acme` has `operator`, and `R`, which moves
/// there, has `member`.
struct Program {
    print: String,
    lib: String,
    own: String,
    main: String,
}

impl Program {
    fn new(operator: &str, member: &str, value: &str) -> Self {
        let lib = format!(
            "#pragma once
#include <ostream>
#include <type_traits>
namespace acme {{
struct raw {{}};
{operator}
}}
"
        );
        let own = format!(
            "#pragma once
namespace legacy {{
struct R {{ {member} }};
inline int one() {{ return 1; }}
}}
"
        );
        let main = format!(
            "#include \"own.h\"
#include \"dep/b.h\"
#include \"dep/print.h\"
int main() {{
  using Printer = FindFirstPrinter<legacy::R, void, StreamPrinter, FallbackPrinter>::type;
  return {value};
}}
"
        );
        Self { print: PRINT.to_owned(), lib, own, main }
    }

    fn asking_in_return(mut self) -> Self {
        self.print = self.print.replace(IN_DEFAULT, IN_RETURN);
        assert_ne!(self.print, PRINT);
        self
    }

    fn files(&self) -> [(&'static str, &str); 4] {
        [
            ("dep/b.h", &self.lib),
            ("dep/print.h", &self.print),
            ("own.h", &self.own),
            ("m.cpp", &self.main),
        ]
    }

    /// What it returns, and what it returns once `legacy` is `acme`.
    fn values(&self, compiler: &Compiler, standard: &str) -> [i32; 2] {
        by_hand(&self.files(), compiler, standard)
    }
}

/// What the program `files` returns, as it is and moved by hand.
fn by_hand(files: &[(&str, &str)], compiler: &Compiler, standard: &str) -> [i32; 2] {
    ["legacy", "acme"].map(|name| {
        let root = test_root("wp937-by-hand");
        for (file, text) in files {
            let file = root.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text.replace("legacy", name)).unwrap();
        }
        value(compiler, standard, &root, "-O0")
    })
}

/// Runs `check` with each compiler, the standards in turn, and once with the ladders.
fn each(standards: [&str; 2], mut check: impl FnMut(&Compiler, &str, &str)) {
    for (compiler, standard) in compilers().iter().zip(standards.into_iter().cycle()) {
        check(compiler, standard, ENGINE);
    }
    check(&clang(), standards[0], LADDERS);
}

/// The findings of `ran` that are not undecided rows.
fn decided(ran: &Ran) -> Vec<(FindingKind, String)> {
    let (_, findings) = judged(ran, "/m.cpp");
    findings.into_iter().filter(|(kind, _)| *kind != DerivedIndeterminate).collect()
}

/// The rows of verify that nothing but the comparison of the code accepted.
fn accepted_by_the_code(ran: &Ran, name: &str, kind: FindingKind) {
    let (counters, findings) = judged(ran, "/m.cpp");
    let holder = findings.iter().find(|(_, of)| of.contains(name));
    assert_eq!(holder.map(|(kind, _)| *kind), Some(kind), "{}: {findings:?}", ran.at);
    // Verify alone does not accept it, and has nothing that it says was found.
    assert!(first_shard(ran, "/m.cpp").by_outcome.is_none(), "{}", ran.at);
    assert_eq!(counters.get("found_differs"), Some(&0), "{}: {counters:?}", ran.at);
    decided_in(ran, "/m.cpp");
}

/// The match holds in both images, and in the second one it tried one more
/// candidate and dropped it. Verify keeps its finding, and the compiled code, which
/// is equal, accepts the reader: the match has no whole account, and has one.
#[test]
fn a_candidate_that_a_match_drops_is_decided_by_the_code() {
    let _back_out = back_out::back_out();
    let program = Program::new(FORWARDS, POINTER, SELECTED);
    let whole = Program::new(FORWARDS, POINTER, SELECTED).asking_in_return();
    let cases = [("default", &program), ("return", &whole)]
        .map(|(tag, program)| Case::new(&format!("candidate-{tag}"), &program.files()));
    each(STANDARDS, |compiler, standard, mode| {
        for (case, program) in cases.iter().zip([&program, &whole]) {
            assert_eq!(program.values(compiler, standard), [2, 2]);
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            moved(&ran, compiler, standard, [2, 2]);
            // The library's own candidate for a stream that is no lvalue has a
            // constraint without a whole account.
            let is_whole = program.print != PRINT && standard == "c++17";
            let kind = if is_whole { DerivedChanged } else { DerivedIndeterminate };
            accepted_by_the_code(&ran, "match of FindFirstPrinter<", kind);
        }
    });
}

/// The candidate that is dropped leaves an instantiation, and a delegation says no
/// more of it. Verify has a finding of its own for what it defines, whether or not the
/// program sees it.
#[test]
fn what_a_dropped_candidate_instantiates_is_refused() {
    let _back_out = back_out::back_out();
    let program = |value: &str| {
        let mut program = Program::new(INJECTS, POINTER, value);
        let asks = "template <class T> int asks() { return acme::sees<T>(0); }\nint main()";
        program.main = program.main.replace("int main()", asks);
        program
    };
    let programs = [
        ("unseen", program(SELECTED), 2, None),
        ("seen", program(&format!("{SELECTED} + acme::sees<acme::Tag>(0)")), 3, Some("main()")),
        (
            "seen-inside",
            program(&format!("{SELECTED} + asks<acme::Tag>()")),
            3,
            Some("asks<acme::Tag>()::<definition>"),
        ),
    ]
    .map(|(tag, program, after, sees)| {
        let case = Case::new(&format!("instantiates-{tag}"), &program.files());
        (case, program, after, sees)
    });
    let defined = (SideEffectUnplaced, "acme::found(acme::Tag)::<injected_friend>".to_owned());
    let (compiler, standard) = (clang(), "c++17");
    for (case, program, after, sees) in &programs {
        assert_eq!(program.values(&compiler, standard), [2, *after]);
        let ran = case.run(&compiler, standard, &[ENGINE, CLOSED]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        let decided = decided(&ran);
        assert!(decided.contains(&defined), "{}: {decided:?}", ran.at);
        let changed = |name| decided.iter().any(|(_, of)| of == name);
        assert!(sees.is_none_or(changed), "{}: {decided:?}", ran.at);
        assert_eq!(decided.len() > 1, sees.is_some(), "{}: {decided:?}", ran.at);
    }
}

/// The match holds in both images, and its `<<` is the one of the destination in
/// the second. What refuses is the row of the operands of `PrintValue`; if the
/// result has another type, also the function that asks for its size.
#[test]
fn another_operator_that_a_match_selects_is_refused() {
    let _back_out = back_out::back_out();
    let silent = Program::new(TAKES, POINTER, SELECTED);
    let another = Program::new(TAKES_AND_RETURNS_ANOTHER, POINTER, RETURNED);
    let prints = (DerivedChanged, PRINTS.to_owned());
    let cases = [("silent", &silent), ("another", &another)]
        .map(|(tag, program)| Case::new(&format!("operator-{tag}"), &program.files()));
    each(STANDARDS, |compiler, standard, mode| {
        assert_eq!(silent.values(compiler, standard), [2, 2]);
        assert_eq!(another.values(compiler, standard), [2, 1]);
        let [first, second] = &cases;
        let ran = first.run(compiler, standard, &[mode, CLOSED]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        found_another(&ran, "/m.cpp", FOUND);
        assert_eq!(decided(&ran), std::slice::from_ref(&prints), "{}", ran.at);
        let ran = second.run(compiler, standard, &[mode, CLOSED]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert_eq!(decided(&ran), [(Changed, "main()".into()), prints.clone()], "{}", ran.at);
    });
}

/// `R` cannot be printed before the move and can after it, so another partial
/// specialization is selected.
#[test]
fn another_match_that_a_match_makes_is_refused() {
    let _back_out = back_out::back_out();
    let program = Program::new(TAKES, "const int *p;", SELECTED);
    let case = Case::new("match-made", &program.files());
    each(STANDARDS, |compiler, standard, mode| {
        assert_eq!(program.values(compiler, standard), [3, 2]);
        let ran = case.run(compiler, standard, &[mode, CLOSED]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        let definition = format!("{CLASS}::<definition>");
        let mut derived = decided(&ran);
        assert_eq!(derived.remove(0), (Changed, "main()".into()), "{}", ran.at);
        derived.sort_by(|a, b| a.1.cmp(&b.1));
        // What the deduction tried of the library in C++23 is not accounted for.
        let names = [CLASS, &definition, DEDUCES];
        let names = &names[..if standard == "c++17" { 3 } else { 2 }];
        let names: Vec<_> = names.iter().map(|&name| (DerivedChanged, name.to_owned())).collect();
        assert_eq!(derived, names, "{}", ran.at);
    });
}

/// `W` has two constructors. The better one wants a `pick`, and the name that
/// moves gives it one.
const CONVERTS: &str = "struct W { int v;
  template <class U, class = decltype(pick(0u, U()))> constexpr W(U, int) : v(2) {}
  template <class U> constexpr W(U, long) : v(1) {} };
";

/// The program of a template that converts a braced list, and what is asked of it.
fn braced(takes: &str, template: &str, asks: &str, value: &str) -> String {
    format!(
        "#include \"dep/lib.h\"
{CONVERTS}constexpr int take(W w) {{ return {takes}; }}
{template}
namespace legacy {{ template <class T> constexpr int pick(unsigned, T) {{ return 2; }} }}
{asks}
namespace legacy {{ inline int emitted() {{ return 0; }} }}
int main() {{ return legacy::emitted() + {value}; }}
"
    )
}

const BRACED: &str =
    "#pragma once\nnamespace acme { struct X { constexpr explicit X(unsigned = 0) {} }; }\n";
/// What was tried and dropped before the move.
const DROPPED: &str =
    "bindings in deduction of template <class, class> W::W(type-parameter-0-0, int)<acme::X>";
const CONCEPTS: [&str; 2] = ["c++20", "c++23"];

/// A constructor that converts a braced list is selected after the move and was
/// dropped before it, and the front end has no row and no delegation for the one it
/// selects: the only trace is the candidate that was dropped. The unit writes it, so
/// verify alone does not accept the reader. Nor does the comparison, also where the
/// template is used in a function: the row of the candidate is one of the class `W`,
/// which is no place that code is emitted for.
#[test]
fn another_constructor_of_a_braced_list_is_not_accepted_by_verify() {
    let _back_out = back_out::back_out();
    let function = "template <class T> requires C<T> constexpr int S() { return 1; }";
    let concept = |body: &str| format!("template <class T> concept C = {body};\n{function}");
    let forms = [
        (
            "default",
            "template <class T, int N = (take({T(), 0}) > 0)> struct S { enum { v = 1 }; };".into(),
            "S<acme::X>::v",
            "bindings in default argument 2 of S for <acme::X>",
            STANDARDS,
        ),
        (
            "requires",
            concept("requires { take({T(), 0}); }"),
            "S<acme::X>()",
            "bindings in the satisfaction of C<acme::X>",
            CONCEPTS,
        ),
        (
            "nested",
            concept("requires { requires take({T(), 0}) > 0; }"),
            "S<acme::X>()",
            "bindings in the satisfaction of C<acme::X>",
            CONCEPTS,
        ),
    ];
    for (tag, template, one, row, standards) in forms {
        let asserted = (format!("static_assert({one} == 1);"), "0");
        let used = (format!("int use() {{ return {one}; }}"), "use()");
        let cases = [asserted, used].map(|(asks, value)| {
            let text = braced("1", &template, &asks, value);
            let tag = format!("list-{tag}-{}", value.len());
            Case::new(&tag, &[("dep/lib.h", BRACED), ("m.cpp", &text)])
        });
        // What tells the constructor that the list selects.
        let tells = braced("w.v", &template, "", "take({acme::X(), 0})");
        each(standards, |compiler, standard, mode| {
            let tells = [("dep/lib.h", BRACED), ("m.cpp", &*tells)];
            assert_eq!(by_hand(&tells, compiler, standard), [1, 2]);
            for case in &cases {
                let ran = case.run(compiler, standard, &[mode, CLOSED]);
                assert_eq!(ran.patch, "", "{}", ran.at);
                let (counters, findings) = judged(&ran, "/m.cpp");
                let mut findings: Vec<_> = findings.iter().map(|(k, n)| (*k, n.as_str())).collect();
                findings.sort_unstable_by_key(|row| row.1);
                let mut names = [DROPPED, row];
                names.sort_unstable();
                assert_eq!(findings, names.map(|name| (DerivedChanged, name)), "{}", ran.at);
                assert_eq!(counters.get("found_differs"), Some(&0), "{}: {counters:?}", ran.at);
                assert!(first_shard(&ran, "/m.cpp").by_outcome.is_none(), "{}", ran.at);
                // The code is equal, and the row is in none that it knows.
                if mode == ENGINE {
                    left_open(&ran, "have no known place");
                }
            }
        });
    }
}

/// The same, where the constructor changes what the program returns: the comparison
/// says that the code of the function that returns it differs.
#[test]
fn another_constructor_of_a_braced_list_that_changes_a_value_is_refused() {
    let _back_out = back_out::back_out();
    let forms = [
        (
            "default",
            "template <class T, int N = take({T(), 0})> struct S { enum { v = N }; };",
            "S<T>::v",
            STANDARDS,
        ),
        (
            "nested",
            "template <class T> concept C = requires { requires take({T(), 0}) == 1; };
template <class T> struct S { enum { v = 2 }; };
template <class T> requires C<T> struct S<T> { enum { v = 1 }; };",
            "S<T>::v",
            CONCEPTS,
        ),
    ];
    for (tag, template, value, standards) in forms {
        let template =
            format!("{template}\ntemplate <class T> int returned() {{ return {value}; }}");
        let text = braced("w.v", &template, "", "returned<acme::X>()");
        let files = [("dep/lib.h", BRACED), ("m.cpp", &*text)];
        let case = Case::new(&format!("list-value-{tag}"), &files);
        each(standards, |compiler, standard, mode| {
            assert_eq!(by_hand(&files, compiler, standard), [1, 2]);
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            assert_eq!(ran.patch, "", "{}", ran.at);
            assert!(judged(&ran, "/m.cpp").1.iter().any(|(_, name)| name == DROPPED), "{}", ran.at);
            if mode == ENGINE {
                left_open(&ran, OTHER);
            }
        });
    }
}
