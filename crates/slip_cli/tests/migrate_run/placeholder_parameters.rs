//! WP-784, whole runs: a non-type template parameter whose type is a class
//! template with no arguments (`template <F X> struct W`).
//!
//! A file with one was refused for a wrong record that the front end does not
//! write any more. Now the parameter is compared like any other, by the
//! template that `F` means. The wrong twins make another `F` the one meant.
//!
//! `libstdc++` 16.1 has such parameters in `<utility>` at C++26 and in
//! `<mdspan>` at C++23.
use super::trait_builtin_constrained::assert_gcc13_exits;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp584_compilers::published;
use super::wp609_gate::gnu_exit;
use super::wp636_stays::control;
use super::*;

/// `template <F X>` is C++20.
const STANDARDS: &[&str] = &["c++20", "c++23"];
/// A variable or a `new` whose type is a template with no arguments is C++17.
const FROM_17: &[&str] = &["c++17", "c++20", "c++23"];
/// With C++26, which has the parameter in the standard library.
const FROM_20: &[&str] = &["c++20", "c++23", "c++26"];
/// The modes, the judged engine first, so that its own row fails if it
/// publishes.
const ENGINE: &[&str] = &["--judged-control"];
const LADDERS: &[&str] = &["--site-ladders"];
const ORDINARY: &[&str] = &[];

/// A class template `F` whose `id` is 7 or 50.
fn class(id: u8) -> String {
    format!(
        "template <class T> struct F {{ T v; constexpr F(T t) : v(t) {{}} \
         static constexpr int id = {id}; }};\n"
    )
}

const W: &str = "template <F X> struct W { W *p; static constexpr int n = decltype(X)::id; };";

/// `body` in `legacy`, and a program that returns `value`.
fn owned(body: &str, value: &str) -> String {
    format!("namespace legacy {{ {body} }}\nint main() {{ return {value}; }}\n")
}

/// `m.cpp` includes the read-only `dep/shape.h`.
fn run_with_header(
    tag: &str,
    standard: &str,
    header: &str,
    owned: &str,
    options: &[&str],
) -> (case_scratch::Scratch, Value, String) {
    let root = test_root(tag);
    let source = format!("#include \"dep/shape.h\"\n{owned}");
    let files = [("dep/shape.h", header)];
    let (code, said, summary) =
        run_to_end(&root, "40", &source, "", &files, (options, standard), |_| {});
    let stopped = get_str(&summary, "stop_reason") == Some("fold_error");
    assert_eq!(code, i32::from(stopped), "{tag}: {said}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    (root, summary, patch)
}

/// The exit code of `text` beside `header`, by g++ 13 (if it takes the
/// program) and Clang. At C++26 the first is g++ 16, on a host that has it.
fn assert_exits(
    tag: &str,
    standard: &str,
    root: &Path,
    (header, text): (&str, &str),
    gcc: bool,
    value: i32,
) {
    let dir = root.join(format!("exits-{value}"));
    fs::create_dir_all(dir.join("dep")).unwrap();
    fs::write(dir.join("dep/shape.h"), header).unwrap();
    fs::write(dir.join("m.cpp"), text).unwrap();
    if gcc && standard == "c++26" {
        let exit =
            gnu_exit("g++-16", &dir, &["-std=c++26"], header, &text.replace("shape.h", "d.h"));
        assert_eq!(exit.unwrap_or(value), value, "{tag}: {text}");
    } else if gcc {
        assert_gcc13_exits(tag, standard, &dir, value);
    }
    let clang = clang_runs_standard(standard, &dir.join("m.cpp"), &dir.join("prog"), None);
    assert_eq!(clang, value, "{tag}: {text}");
}

/// The program returns 7 as written and 50 when `legacy` is `acme` everywhere.
fn assert_changes(tag: &str, standard: &str, root: &Path, header: &str, owned: &str, gcc: bool) {
    let source = format!("#include \"dep/shape.h\"\n{owned}");
    assert_exits(tag, standard, root, (header, &source), gcc, 7);
    assert_exits(tag, standard, root, (header, &source.replace("legacy", "acme")), gcc, 50);
}

/// `acme` has an `F` of its own.
fn hidden() -> String {
    format!("{}namespace legacy {{ }}\nnamespace acme {{ {} }}\n", class(7), class(50))
}

/// What makes the unqualified `F` mean another template in `acme`.
fn other_names() -> Vec<(&'static str, String)> {
    let (seven, fifty) = (class(7), class(50));
    vec![
        ("hidden", hidden()),
        (
            "inline-namespace",
            format!(
                "{seven}namespace legacy {{ }}\n\
                 namespace acme {{ inline namespace v2 {{ {fifty} }} }}\n"
            ),
        ),
        (
            "using-declaration",
            format!(
                "namespace lib {{ {seven} }}\nnamespace lib2 {{ {fifty} }}\n\
                 namespace legacy {{ using lib::F; }}\nnamespace acme {{ using lib2::F; }}\n"
            ),
        ),
        (
            "alias-template",
            format!(
                "namespace lib {{ {seven} }}\nnamespace lib2 {{ {fifty} }}\n\
                 namespace legacy {{ template <class T> using F = lib::F<T>; }}\n\
                 namespace acme {{ template <class T> using F = lib2::F<T>; }}\n"
            ),
        ),
    ]
}

/// A template whose parameter's placeholder is its own template parameter.
const TTP: &str = "template <template <class> class TT> struct Q { \
                   template <TT X> struct V { V *p; static constexpr int n = decltype(X)::id; }; };";
/// `S` has another deduced type in `acme`, because the guide of `F` calls
/// another `probe`.
const GUIDE: &str = "\
template <class T> long probe(T);
template <class T> struct F {
  int v;
  template <class U> constexpr F(U u) : v(u.n) {}
  static constexpr int id = sizeof(T) == sizeof(long) ? 7 : 50;
};
template <class U> F(U) -> F<decltype(probe(U{}))>;
@W@
namespace legacy { }
namespace acme { template <class T> requires (sizeof(T) > 0) char probe(T); }
";
/// `Q` has a template template parameter with a placeholder in it.
const OF_TEMPLATE: &str = "\
template <F X> struct C { static constexpr int n = 1; }; \
template <template <F> class TT> struct Q { Q *p; template <F X> struct I { \
I *q; static constexpr int n = TT<X>::n * 0 + decltype(X)::id; }; };";

/// Runs the three modes. No patch may be there, and the program must change
/// its value when everything moves. `ordinary` is the end of the last mode.
fn is_not_published(name: &str, header: &str, owned: &str, ordinary: &str) {
    is_not_published_at(STANDARDS, name, header, owned, ordinary);
}

fn is_not_published_at(standards: &[&str], name: &str, header: &str, owned: &str, ordinary: &str) {
    for &standard in standards {
        for (mode, options, stop) in [
            ("engine", ENGINE, "base_verified"),
            ("ladders", LADDERS, "base_verified"),
            ("ordinary", ORDINARY, ordinary),
        ] {
            let tag = format!("placeholder-{name}-{mode}-{standard}");
            let (root, summary, patch) = run_with_header(&tag, standard, header, owned, options);
            assert!(patch.is_empty(), "{tag}: published\n{patch}");
            assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
            if mode == "engine" {
                let kinds = refusals_of(&summary);
                assert!(kinds.iter().any(|kind| kind.ends_with("Changed")), "{tag}: {kinds:?}");
                assert_changes(&tag, standard, &root, header, owned, true);
            }
        }
    }
}

/// The kinds of the rows for which the engine keeps units where they are. A
/// row without evidence is about a use, not a finding.
fn refusals_of(summary: &Value) -> Vec<String> {
    rows(control(summary), "stays")
        .iter()
        .flat_map(|stay| rows(get_field(stay, "unpublished").unwrap(), "readers"))
        .flat_map(|reader| rows(reader, "rows"))
        .filter_map(|row| get_str(get_field(row, "evidence")?, "kind"))
        .map(str::to_owned)
        .collect()
}

/// A mode publishes an image that returns 7, as the program does. The whole
/// text with `acme` for `legacy` returns 50.
fn publishes_seven(
    tag: &str,
    standard: &str,
    options: &[&str],
    header: &str,
    owned: &str,
    gcc: bool,
) {
    let (root, summary, patch) = run_with_header(tag, standard, header, owned, options);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
    assert!(!patch.is_empty(), "{tag}: {summary:?}");
    let image = fs::read_to_string(published(&root)).unwrap();
    assert_changes(tag, standard, &root, header, owned, gcc);
    assert_exits(tag, standard, &root, (header, &image), gcc, 7);
}

/// Another `F` is meant at the new place: one of `acme` hides it, or one of an
/// inline namespace of `acme`.
#[test]
fn a_parameter_that_would_take_another_template_is_not_published() {
    let used = owned(W, "legacy::W<1>::n");
    for (name, header) in other_names().into_iter().take(2) {
        is_not_published(name, &header, &used, "base_verified");
    }
    let of_template = owned(OF_TEMPLATE, "legacy::Q<legacy::C>::I<1>::n");
    is_not_published("of-template", &hidden(), &of_template, "base_verified");
}

/// `F X` comes from a read-only macro, so no edit can keep its meaning. With the
/// using-declaration the ordinary run ends in the fold, as it did with the
/// refusal; with the alias template its patch is empty.
#[test]
fn a_parameter_in_a_read_only_macro_is_not_published() {
    let used = owned(&W.replace("<F X>", "<PARAM>"), "legacy::W<1>::n");
    let ordinary = ["base_verified", "base_verified", "fold_error", "refusal_free"];
    for ((name, header), ordinary) in other_names().into_iter().zip(ordinary) {
        let header = format!("{header}#define PARAM F X\n");
        is_not_published(&format!("macro-{name}"), &header, &used, ordinary);
    }
}

/// The two forms beside those of the macro where the name is written in the
/// owned file: every mode writes it out as what it means, and the value stays.
#[test]
fn a_parameter_named_through_a_declaration_of_the_old_place_keeps_its_template() {
    let used = owned(W, "legacy::W<1>::n");
    for &standard in STANDARDS {
        for (name, header) in other_names().into_iter().skip(2) {
            for (mode, options) in
                [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", ORDINARY)]
            {
                let tag = format!("placeholder-{name}-{mode}-{standard}");
                publishes_seven(&tag, standard, options, &header, &used, true);
            }
        }
    }
}

/// `template <TT X>` with a template template parameter `TT`. g++ 13 and 16.1
/// reject this form ("could not convert"), so its values are Clang's alone.
#[test]
fn a_template_template_parameter_as_a_placeholder_keeps_its_template() {
    // `Q` is read-only, and `Q<F>` is written in the owned file.
    let outside = format!("{TTP}\n{}", hidden());
    let named = "using U = Q<F>; struct K { static constexpr int n = U::V<1>::n; };";
    // `Q` moves too.
    let inside = format!("{TTP} struct K {{ static constexpr int n = Q<F>::V<1>::n; }};");
    for &standard in STANDARDS {
        for (name, header, body, publishers) in [
            ("outside", outside.as_str(), named, ["ordinary"].as_slice()),
            ("inside", hidden().as_str(), inside.as_str(), &["engine", "ladders"]),
        ] {
            let owned = owned(body, "legacy::K::n");
            for (mode, options) in
                [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", ORDINARY)]
            {
                let tag = format!("placeholder-ttp-{name}-{mode}-{standard}");
                if publishers.contains(&mode) {
                    publishes_seven(&tag, standard, options, header, &owned, false);
                    continue;
                }
                let (root, summary, patch) =
                    run_with_header(&tag, standard, header, &owned, options);
                assert!(patch.is_empty(), "{tag}: published\n{patch}");
                let stop = get_str(&summary, "stop_reason");
                assert_eq!(stop, Some("base_verified"), "{tag}: {summary:?}");
                assert_changes(&tag, standard, &root, header, &owned, false);
            }
        }
    }
}

/// The template and the text of the use are the same, and the argument has
/// another type: `W<F<long>{3}>` as written, `W<F<char>{3}>` when `S` moves.
/// The row of `n` names the instantiation, so it has the deduced type.
#[test]
fn a_use_whose_argument_deduces_another_type_is_not_published() {
    let returns = "namespace legacy { struct S { int n = 3; }; }\nint main() { return @; }\n";
    let taken = "template <F X> struct W { W *p; };\n\
                 template <F X> constexpr int look(W<X>) { return decltype(X)::id; }";
    for (name, class, value) in [
        ("guide-member", W, "W<legacy::S{}>::n"),
        ("guide-function", taken, "look(W<legacy::S{}>{})"),
    ] {
        let header = GUIDE.replace("@W@", class);
        is_not_published(name, &header, &returns.replace('@', value), "base_verified");
    }
    let header = GUIDE.replace("@W@", W);
    let used = returns.replace('@', "W<legacy::S{}>::n");
    let tag = "placeholder-guide-rows";
    let (_root, summary, _) = run_with_header(tag, "c++20", &header, &used, ENGINE);
    let text = format!("{summary:?}");
    for deduced in ["refers to W<F<long>{3}>::n", "refers to W<F<char>{3}>::n"] {
        assert!(text.contains(deduced), "{deduced}: {text}");
    }
}

/// `F` moves with the templates that name it: the body of `legacy`, a value and
/// what it is.
const PLACES: &[(&str, &str, &str, i32)] = &[
    ("class", W, "legacy::W<1>::n", 7),
    ("two-instantiations", W, "legacy::W<1.0>::n + legacy::W<1>::n", 14),
    (
        "variable",
        "template <F X> constexpr int var = X.v; \
         template <F X> struct W { W *p; static constexpr int n = var<X>; };",
        "legacy::W<4>::n + legacy::var<3>",
        7,
    ),
    (
        "alias",
        "template <F X> struct W { W *p; static constexpr int n = decltype(X)::id; }; \
         template <F X> using A = W<X>;",
        "legacy::A<1>::n",
        7,
    ),
    ("function", "template <F X> int f() { return X.v + decltype(X)::id; }", "legacy::f<1>()", 8),
    (
        "nested",
        "struct O { template <F X> struct I { I *p; static constexpr int n = decltype(X)::id; }; };",
        "legacy::O::I<1>::n",
        7,
    ),
    (
        "nested-in-template",
        "template <class T> struct O { template <F X> struct I { I *p; \
         static constexpr int n = decltype(X)::id + sizeof(T); }; };",
        "legacy::O<char>::I<1>::n",
        8,
    ),
    (
        "partial",
        "template <F X, class T> struct W { W *p; static constexpr int n = 1; }; \
         template <F X> struct W<X, int> { W *p; static constexpr int n = decltype(X)::id; };",
        "legacy::W<1, int>::n + legacy::W<1, char>::n",
        8,
    ),
    (
        "pack",
        "template <F... Xs> struct W { W *p; \
         static constexpr int n = (0 + ... + decltype(Xs)::id); };",
        "legacy::W<1, 2.0>::n",
        14,
    ),
    (
        "default",
        "template <F X = 1> struct W { W *p; static constexpr int n = decltype(X)::id; };",
        "legacy::W<>::n",
        7,
    ),
    (
        "nested-name",
        "namespace in { using legacy::F; } \
         template <in::F X> struct W { W *p; static constexpr int n = decltype(X)::id; };",
        "legacy::W<1>::n",
        7,
    ),
    (
        "global-nested-name",
        "template <::legacy::F X> struct W { W *p; static constexpr int n = decltype(X)::id; };",
        "legacy::W<1>::n",
        7,
    ),
    (
        "auto",
        "template <auto X> struct W { W *p; static constexpr int n = X.v; };",
        "legacy::W<legacy::F(4)>::n",
        4,
    ),
    (
        "decltype-auto",
        "template <decltype(auto) X> struct W { W *p; static constexpr int n = X.v; };",
        "legacy::W<legacy::F(4)>::n",
        4,
    ),
    (
        "conversion",
        "template <F X> struct W { constexpr operator int() const { return X.v; } };",
        "int(legacy::W<6>{})",
        6,
    ),
    (
        "alias-as-placeholder",
        "template <class T> using B = F<T>; \
         template <B X> struct W { W *p; static constexpr int n = decltype(X)::id; };",
        "legacy::W<1>::n",
        7,
    ),
    (
        "friend",
        "template <F X> struct W { friend int g(W) { return decltype(X)::id; } };",
        "g(legacy::W<1>{})",
        7,
    ),
    (
        "out-of-class",
        "template <F X> struct W { int m(); }; template <F X> int W<X>::m() { return X.v; }",
        "legacy::W<6>{}.m()",
        6,
    ),
    (
        "of-template",
        "template <F X> struct C { static constexpr int n = decltype(X)::id; }; \
         template <template <F> class TT> struct Q { Q *p; static constexpr int n = TT<1>::n; };",
        "legacy::Q<legacy::C>::n",
        7,
    ),
];

/// Every place moves with an equal value, the first one in the other modes too.
#[test]
fn a_parameter_moves_with_its_template_at_every_place() {
    for (at, (name, body, value, exit)) in PLACES.iter().enumerate() {
        let source = owned(&format!("{}{body}", class(7)), value);
        moves(STANDARDS, name, &source, *exit, at == 0);
    }
}

/// `source` moves whole, with the same value: in the engine at every standard,
/// with `every_mode` in the other modes at C++23.
fn moves(standards: &[&str], name: &str, source: &str, exit: i32, every_mode: bool) {
    let mut runs: Vec<_> = standards.iter().map(|standard| ("engine", ENGINE, *standard)).collect();
    if every_mode {
        runs.extend([("ladders", LADDERS, "c++23"), ("ordinary", ORDINARY, "c++23")]);
    }
    for (mode, options, standard) in runs {
        let tag = format!("placeholder-moves-{name}-{mode}-{standard}");
        let root = test_root(&tag);
        let (code, said, summary) =
            run_to_end(&root, "40", source, "", &[], (options, standard), |_| {});
        assert_eq!(code, 0, "{tag}: {said}");
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}: {summary:?}");
        assert!(!patch.is_empty(), "{tag}: {summary:?}");
        let image = fs::read_to_string(published(&root)).unwrap();
        assert!(image.contains("namespace acme"), "{tag}: {image}");
        for text in [source, &image] {
            assert_exits(&tag, standard, &root, ("", text), true, exit);
        }
    }
}

/// The two shapes for which the front end once wrote a wrong record (WP-218):
/// a variable template and a `new` whose type is `H2` with no arguments.
#[test]
fn an_undeduced_variable_or_new_expression_moves() {
    for (name, source, exit) in [
        (
            "variable-template",
            "namespace legacy { template <class T> struct H2 { static constexpr int id = 7; H2(T) {} }; \
             template <class T> inline H2 vt2 = T{}; }\n\
             auto *use = &legacy::vt2<int>;\nint main() { return use->id; }\n",
            7,
        ),
        (
            "new-expression",
            "namespace legacy { template <class T> struct H2 { T v; H2(T t) : v(t) {} }; \
             int pick(...) { return 3; } int pick(H2<int> *) { return 4; } \
             template <class T> int f(T t) { return pick(new H2(t)) + pick(new H2{t}); } }\n\
             int main() { return legacy::f(1); }\n",
            8,
        ),
        (
            "unmoved-variable-template",
            "template <class T> struct H2 { static constexpr int id = 7; H2(T) {} };\n\
             template <class T> inline H2 vt2 = T{};\nauto *use = &vt2<int>;\n\
             namespace legacy { struct S { int n = 3; }; }\nint main() { return legacy::S{}.n; }\n",
            3,
        ),
        (
            "unmoved-new-expression",
            "int pick(...);\ntemplate <class T> struct H2 { H2(T) {} };\n\
             template <class T> void f(T t) { pick(new H2(t)); pick(new H2{t}); }\n\
             namespace legacy { struct S { int n = 3; }; }\nint main() { return legacy::S{}.n; }\n",
            3,
        ),
    ] {
        moves(FROM_17, name, source, exit, true);
    }
}

/// The same two shapes, and `acme` has an `H2` of its own. In the second pair
/// the name comes from a read-only macro.
#[test]
fn a_variable_or_new_expression_that_would_take_another_template_is_not_published() {
    let class = |id: u8| {
        format!(
            "template <class T> struct H2 {{ T v; H2(T t) : v(t) {{}} \
             static constexpr int id = {id}; }};\n"
        )
    };
    let header = format!(
        "{}#define TYPE H2\nnamespace legacy {{ }}\nnamespace acme {{ {} }}\n",
        class(7),
        class(50)
    );
    for (name, body, value) in [
        ("variable", "template <class T> inline @ var = T{};", "legacy::var<int>.id"),
        ("new", "template <class T> int f(T t) { return (new @(t))->id; }", "legacy::f(1)"),
    ] {
        for written in ["H2", "TYPE"] {
            let owned = owned(&body.replace('@', written), value);
            let name = format!("{name}-{written}");
            is_not_published_at(FROM_17, &name, &header, &owned, "base_verified");
        }
    }
}

/// Such a template at file scope, which stays, beside a struct that moves: the
/// file was refused as a whole before WP-784, used or not.
#[test]
fn a_struct_beside_a_placeholder_parameter_that_stays_moves() {
    let library = format!("{}{W}\n", class(7));
    for (name, value, exit) in
        [("used", "s.n + W<1>::n", 10), ("unused", "s.n", 3), ("argument", "W<legacy::S{}>::n", 7)]
    {
        let source = format!(
            "{library}namespace legacy {{ struct S {{ int n = 3; }}; }}\n\
             int main() {{ [[maybe_unused]] legacy::S s; return {value}; }}\n"
        );
        moves(STANDARDS, &format!("beside-{name}"), &source, exit, true);
    }
}

/// `std::constant_wrapper` of libstdc++ 16.1, reduced. It is the only template
/// with such a parameter behind `<utility>`, `<any>`, `<atomic>`, `<latch>` and
/// `<semaphore>` at C++26, so one program stands for the five headers.
const CONSTANT_WRAPPER: &str = "\
namespace lib {
template <class T> struct Fixed {
  using type = T;
  constexpr Fixed(type v) noexcept : data(v) {}
  type data;
};
template <Fixed X, class = typename decltype(Fixed(X))::type> struct Constant;
template <class T> concept Param = requires { typename Constant<T::value>; };
struct Operators {
  template <Param L, Param R> friend constexpr auto operator+(L, R) noexcept
      -> Constant<(L::value + R::value)> { return {}; }
};
template <Fixed X, class> struct Constant : Operators {
  static constexpr const auto &value = X.data;
  using type = Constant;
  using value_type = typename decltype(X)::type;
};
}
";
/// `std::integral_constant` of `<type_traits>`, reduced and with the operator
/// of the other one. Its parameter has a plain type, and it was never refused.
const INTEGRAL_CONSTANT: &str = "\
namespace lib {
template <class T, T v> struct Constant {
  static constexpr T value = v;
  using type = Constant;
  using value_type = T;
};
template <class T, T l, T r>
constexpr auto operator+(Constant<T, l>, Constant<T, r>) noexcept -> Constant<T, l + r> {
  return {};
}
}
";

/// A file that includes the library's template moves, whether it uses it or
/// not. In the wrong twin `acme` has a better `operator+` for the value that
/// two constants add up, so the sum is another specialisation after the move.
#[test]
fn a_file_with_the_librarys_constant_wrapper_moves() {
    let beside = "namespace legacy { struct S { int n = 3; }; }\n\
                  int main() { return legacy::S{}.n + 4; }\n";
    let sum = "namespace legacy { struct S { int n; }; \
               template <class T> constexpr T operator+(T l, T r) { return T{l.n + r.n}; } }\n\
               int main() { return decltype(lib::Constant<@{3}>{} + lib::Constant<@{4}>{})::value.n; }\n";
    let better = "namespace acme { template <class T> requires (sizeof(T) > 0) \
                  constexpr T operator+(T, T) { return T{50}; } }\n";
    for (name, library, argument) in [
        ("constant-wrapper", CONSTANT_WRAPPER, "legacy::S"),
        ("integral-constant", INTEGRAL_CONSTANT, "legacy::S, legacy::S"),
    ] {
        let sum = sum.replace('@', argument);
        for &standard in FROM_20 {
            for (used, owned) in [("beside", beside), ("sum", &sum)] {
                for (mode, options) in
                    [("engine", ENGINE), ("ladders", LADDERS), ("ordinary", ORDINARY)]
                {
                    let tag = format!("placeholder-{name}-{used}-{mode}-{standard}");
                    let (root, summary, patch) =
                        run_with_header(&tag, standard, library, owned, options);
                    let stop = get_str(&summary, "stop_reason");
                    assert_eq!(stop, Some("refusal_free"), "{tag}: {summary:?}");
                    assert!(!patch.is_empty(), "{tag}: {summary:?}");
                    let image = fs::read_to_string(published(&root)).unwrap();
                    assert!(image.contains("namespace acme"), "{tag}: {image}");
                    for text in [format!("#include \"dep/shape.h\"\n{owned}"), image] {
                        assert_exits(&tag, standard, &root, (library, &text), true, 7);
                    }
                }
            }
        }
        let name = format!("{name}-wrong");
        is_not_published_at(FROM_20, &name, &format!("{library}{better}"), &sum, "base_verified");
    }
}
