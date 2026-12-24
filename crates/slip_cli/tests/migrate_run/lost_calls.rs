//! A dependent call, resolved by argument-dependent lookup where its
//! template is instantiated, that chooses another function or none in the
//! image. The call stays, and its function or its argument's type moves.
//!
//! These are the wrong images of WP-620's measurement. All but one hold no
//! `using enum`; that one has a twin without it, which is as wrong. Verify
//! refuses each image for a `derived_changed` row on an instantiated entity.
//! With `--site-ladders` no reader with such a row is accepted, so nothing is
//! published (WP-571).
//!
//! KNOWN WRONG, not a wanted result: the ordinary run publishes the two images
//! in which the argument's type moves. Its publication gate does not count the
//! row. The owner is WP-609. When its gate counts the row, that expectation
//! changes.

use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp571_split::migrate_at;
use super::wp584_compilers::{code_at, published};
use super::wp584_engine::verified_at;
use super::wp636_stays::causes;
use super::*;

/// `E` stays and `hit` moves: nothing finds `hit` then.
const ALONE: &str = "namespace legacy { namespace N { struct E { int v; }; \
                     inline int hit(const E&) { return 1; } } }\n";
/// `E` stays and `hit` moves: the base's `hit` is found then.
const BASE: &str = "namespace N_base { struct B {}; \
                    template <class T> int hit(const T&) { return 50; } }\n\
                    namespace legacy { namespace N { struct E : N_base::B {}; \
                    inline RESULT hit(const E&) { return 7; } } }\n";
/// The two calls of `hit` are ambiguous until one of them moves.
const AMBIGUOUS: &str = "namespace N_base { struct B {}; int hit(const B&, int); }\n\
                         namespace legacy { namespace N { struct E : N_base::B {}; \
                         inline int hit(const E&, long) { return 1; } } }\n";
/// `E` and `k` move, `g` and `h` stay: the destination's `g` is found.
const DESTINATION: &str = "#include \"dep/g.h\"\n\
                           namespace legacy { namespace N { enum class E { a = 7 };\n\
                           template <class T> constexpr int g(T, long) { return 7; }\n\
                           template <class T> int h(T, int n = g(T(), 0)) { return n; } } }\n";
const DESTINATION_G: &str = "template <class T, class = void> \
                             constexpr int g(T, int) { return 50; }";

const HIT: &str = "template <class T> concept C = requires (T t) { hit(t); };\n";
const NESTED: &str = "template <class T> struct S { int h(auto) \
                      requires (requires (T t) { hit(t); }) { return 1; } };\n\
                      template <class T> concept K = requires (S<T> s) { s.h(1); };\n";
const FAILS_FIRST: &str = "template <class T> concept C = \
                           requires (T t) { typename T::nope; } || requires (T t) { hit(t); };\n";

/// Name, what is declared outside, the program, and its value: 7, and 50 in
/// the image the ladders reach. `X` is the class `E`, `N` the program's name.
#[allow(clippy::too_many_lines)]
fn programs() -> Vec<(&'static str, String, String, &'static str)> {
    let int = || BASE.replace("RESULT", "int");
    let char = || BASE.replace("RESULT", "char");
    let alone = || ALONE.to_owned();
    let s = str::to_owned;
    vec![
        // Checks whose answer flips.
        (
            "adl_if",
            alone(),
            s("template <class T> int h(T t) \
               { if constexpr (requires { hit(t); }) return 7; else return 50; }"),
            "h(X{})",
        ),
        (
            "adl_specialization",
            alone(),
            format!(
                "{HIT}template <class T> struct S {{ static constexpr int v = 50; }};\n\
                 template <C T> struct S<T> {{ static constexpr int v = 7; }};"
            ),
            "S<X>::v",
        ),
        (
            "nested_array",
            alone(),
            format!("{NESTED}template <class T> struct V {{ char c[K<T> ? 7 : 50]; }};"),
            "sizeof(V<X>)",
        ),
        (
            "nested_if",
            alone(),
            format!(
                "{NESTED}template <class T> int g() \
                 {{ if constexpr (K<T>) return 7; else return 50; }}"
            ),
            "g<X>()",
        ),
        (
            "nested_member",
            alone(),
            format!(
                "{NESTED}template <class T> struct V \
                 {{ static constexpr int v = K<T> ? 7 : 50; }};"
            ),
            "V<X>::v",
        ),
        (
            "abbreviated_member",
            alone(),
            s("struct Z { template <class T> static int g(T t) { return h(t); }\n\
               static int h(auto t) requires (requires { hit(t); }) { return 7; }\n\
               static int h(...) { return 50; } };"),
            "Z::g(X{})",
        ),
        (
            "abbreviated_free",
            alone(),
            s("int h(auto t) requires (requires { hit(t); }) { return 7; }\n\
               int h(...) { return 50; }\ntemplate <class T> int g(T t) { return h(t); }"),
            "g(X{})",
        ),
        (
            "abbreviated_not",
            alone(),
            s("int h(auto t) requires (!requires { hit(t); }) { return 50; }\n\
               int h(...) { return 7; }\ntemplate <class T> int g(T t) { return h(t); }"),
            "g(X{})",
        ),
        (
            "defaulted_equality",
            alone(),
            s("template <class T> struct P { int v; bool operator<=>(const P&) const \
               requires (requires (T t) { hit(t); }) = default; };\n\
               template <class T> int g() \
               { if constexpr (requires (P<T> p) { p == p; }) return 7; else return 50; }"),
            "g<X>()",
        ),
        (
            "constrained_lambda",
            alone(),
            s("template <class T> int g(T t) \
               { auto l = [](auto u) requires (requires { hit(u); }) { return 7; };\n\
               if constexpr (requires { l(t); }) return 7; else return 50; }"),
            "g(X{})",
        ),
        (
            "second_array",
            alone(),
            format!("{FAILS_FIRST}template <class T> struct V {{ char c[C<T> ? 7 : 50]; }};"),
            "sizeof(V<X>)",
        ),
        (
            "second_value",
            alone(),
            format!(
                "{FAILS_FIRST}template <class T> struct V \
                 {{ static constexpr int v = C<T> ? 7 : 50; }};"
            ),
            "V<X>::v",
        ),
        (
            "second_overload",
            alone(),
            format!(
                "{FAILS_FIRST}template <class T> requires C<T> int h(T) {{ return 7; }}\n\
                 int h(...) {{ return 50; }}\ntemplate <class T> int g(T t) {{ return h(t); }}"
            ),
            "g(X{})",
        ),
        (
            "second_not",
            alone(),
            s("template <class T> concept M = !requires (T t) { hit(t); };\n\
               template <class T> concept C = M<T> || requires (T t) { typename T::nope; };\n\
               template <class T> int g() { if constexpr (C<T>) return 50; else return 7; }"),
            "g<X>()",
        ),
        (
            "ambiguous",
            s(AMBIGUOUS),
            s("template <class T> concept C = requires (T t) { hit(t, 1); };\n\
               template <class T> int g(T) { return C<T> ? 50 : 7; }"),
            "g(X{})",
        ),
        // Checks whose answer stays: the call beside them chooses the base's.
        (
            "satisfied",
            int(),
            format!("{HIT}template <C T> int h(T t) {{ return hit(t); }}"),
            "h(X{})",
        ),
        (
            "satisfied_type",
            char(),
            format!("{HIT}template <C T> int h(T t) {{ return sizeof(hit(t)) == 1 ? 7 : 50; }}"),
            "h(X{})",
        ),
        (
            "unsatisfied",
            int(),
            s("template <class T> concept C = requires (T t) { hit(t); typename T::nope; };\n\
               template <class T> int h(T t) \
               { if constexpr (C<T>) return 50; else return hit(t); }"),
            "h(X{})",
        ),
        (
            "unsatisfied_first",
            int(),
            s("template <class T> concept P1 = requires (T t) { typename T::nope; hit(t); };\n\
               template <class T> concept P2 = \
               requires (T t) { typename T::nada; } || sizeof(hit(T{})) == 4;\n\
               template <class T> int h(T t) \
               { if constexpr (!P1<T> && P2<T>) return hit(t); else return 50; }"),
            "h(X{})",
        ),
        (
            "abbreviated_value",
            int(),
            s("template <class T> concept Any = true;\n\
               template <class T> constexpr int sz(T t) { return sizeof(hit(t)); }\n\
               template <class T> struct S \
               { int h(Any auto) requires (sz(T{}) == 4) { return hit(T{}); } };"),
            "S<X>().h(1)",
        ),
        (
            "abbreviated_used",
            int(),
            s("int h(auto t) requires (requires { hit(t); }) { return hit(t); }"),
            "h(X{})",
        ),
        (
            "abbreviated_deduced",
            char(),
            s("auto h(auto t) requires (requires { hit(t); }) { return sizeof(hit(t)); }"),
            "h(X{}) == 1 ? 7 : 50",
        ),
        // The argument's type moves: the enumerator through a `using enum`,
        // and named.
        (
            "using_enum",
            s(DESTINATION),
            s("} namespace legacy { namespace N { \
               template <class T> int k() { using enum E; return h(a); } } } namespace N {"),
            "legacy::N::k<int>()",
        ),
        (
            "enumerator",
            s(DESTINATION),
            s("} namespace legacy { namespace N { \
               template <class T> int k() { return h(E::a); } } } namespace N {"),
            "legacy::N::k<int>()",
        ),
    ]
}

/// What the program prints, a line `<name> <value>` for each program.
fn printed(root: &Path, standard: &str, name: &str, vfs: bool) -> Vec<String> {
    let src = root.join("src");
    let program = root.join(name);
    let mut clang = oracle::oracle().link();
    clang.arg("-w").arg(format!("-std={standard}")).arg("-I").arg(&src);
    if vfs {
        clang.arg("-ivfsoverlay").arg(root.join("vfs.json"));
    }
    clang.arg(src.join("m.cpp"));
    for (name, ..) in programs() {
        clang.arg(src.join(format!("{name}.cpp")));
    }
    let out = clang.arg("-o").arg(&program).output().unwrap();
    assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    let out = proc::program(program).output().unwrap();
    String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect()
}

/// Two migrations of all programs, a file each, at each standard: with ladders
/// and without.
#[test]
fn known_wrong_a_staying_call_that_finds_another_function_is_published() {
    let programs = programs();
    let mut main = "extern \"C\" int printf(const char *, ...);\n".to_owned();
    let (mut calls, mut policy, mut destination) = (String::new(), String::new(), String::new());
    let mut files = Vec::new();
    for (name, outside, body, value) in &programs {
        let text =
            format!("{outside}namespace N {{\n{body}\nint value() {{ return {value}; }}\n}}\n")
                .replace('X', "legacy::N::E")
                .replace('N', name);
        files.push((format!("{name}.cpp"), text));
        writeln!(main, "namespace {name} {{ int value(); }}").unwrap();
        writeln!(calls, "printf(\"{name} %d\\n\", {name}::value());").unwrap();
        if outside == DESTINATION {
            writeln!(destination, "namespace acme {{ namespace {name} {{ {DESTINATION_G} }} }}")
                .unwrap();
        } else {
            writeln!(policy, "stay legacy::{name}::E").unwrap();
        }
    }
    write!(main, "int main() {{\n{calls}}}\n").unwrap();
    files.push(("dep/g.h".to_owned(), destination));
    let files: Vec<_> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let all = |value: i32| -> Vec<String> {
        programs.iter().map(|(name, ..)| format!("{name} {value}")).collect()
    };
    let mut names: Vec<_> = programs.iter().map(|(name, ..)| format!("{name}.cpp")).collect();
    names.sort();
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("lost-calls-{standard}"));
        let options = ["--site-ladders"];
        let summary = run_with_standard(&root, "20", &main, &policy, &files, &options, standard);
        assert_eq!(printed(&root, standard, "pre", false), all(7), "{standard}");
        assert_eq!(get_str(&summary, "stop_reason"), Some("reader_not_accepted"), "{standard}");
        assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), "", "{standard}");
        let listed = get_field(&summary, "not_accepted").unwrap();
        let readers = get_field(listed, "readers").and_then(Value::as_array).unwrap();
        let mut refused = Vec::new();
        for reader in readers {
            let reason = get_field(reader, "reason").unwrap();
            assert_eq!(get_str(reason, "kind"), Some("derived_changed"), "{standard}: {reader:?}");
            let file = Path::new(get_str(reader, "main").unwrap()).file_name().unwrap();
            refused.push(file.to_str().unwrap().to_owned());
        }
        assert_eq!(refused, names, "{standard}");

        let root = test_root(&format!("lost-calls-ordinary-{standard}"));
        let summary = run_with_standard(&root, "20", &main, &policy, &files, &[], standard);
        let known_wrong: Vec<_> = programs
            .iter()
            .map(|(name, outside, ..)| {
                format!("{name} {}", if outside == DESTINATION { 50 } else { 7 })
            })
            .collect();
        assert_eq!(printed(&root, standard, "post", true), known_wrong, "{standard}: {summary:?}");
    }
}

/// The class moves to the namespace in which a read-only header has a better
/// match for the call in the template. The image would build, and the program
/// would return 1. The engine keeps the value, today by publishing nothing.
#[test]
fn a_better_match_beside_the_moved_argument_type_does_not_change_the_value() {
    let dep = "#pragma once
namespace legacy { namespace detail { inline constexpr int inner = 4; } }
namespace acme { template <class X> int hook(X, int) { return 1; } }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return 0; } }
int g();
int main() { return g(); }
";
    let other = "#include \"dep/dep.h\"
namespace legacy {
struct T { int q; };
template <class X> int add(X x) { return hook(x, 0); }
template <class X> int hook(X, long) { return 4; }
}
int g() { return legacy::add(legacy::T{0}); }
";
    let extra = [("dep/dep.h", dep), ("b.cpp", other)];
    for standard in ["c++20", "c++23"] {
        let tag = format!("better-match-{standard}");
        // Builds the sources and what is published. Both return the same.
        let run = migrate_at(standard, &tag, main, &extra, "", &["--judged-control"], None);
        assert_eq!(run.code, 4, "{standard}: {}", run.patch);
    }
}

/// KNOWN WRONG, not a wanted result: every mode publishes an image whose
/// program returns 50 instead of 7. The class moves, and an overload in its
/// new namespace makes the compiler instantiate one of two templates earlier
/// than before. What they do when the program starts or ends then runs in the
/// other order. No name in the sources selects anything else. A comparison of
/// what runs at start-up (WP-631, Part B or its successor) turns the
/// expectations round. `by_clang` is the value of the image with Clang. With
/// GCC it is 50.
fn start_up_order(tag: &str, dep: &str, main: &str, by_clang: i32) {
    wrong_value(&format!("start-up-{tag}"), dep, main, by_clang);
}

/// Every mode publishes an image whose program returns `by_clang`, or 50 with
/// GCC, and the sources return 7.
fn wrong_value(tag: &str, dep: &str, main: &str, by_clang: i32) {
    // Prints that GCC's half is skipped where GCC 14 is not installed.
    let gcc = gcc(&format!("a known wrong image ({tag})"));
    let extra = [("dep/dep.h", dep)];
    for standard in ["c++20", "c++23"] {
        for mode in [&[][..], &["--site-ladders"], &["--judged-control"]] {
            let at = format!("{tag}-{standard}{}", mode.concat());
            let root = test_root(&at);
            let declared = root.join("declared.decl").into_os_string().into_string().unwrap();
            let options = [mode, &["--declared", &declared]].concat();
            let summary = run_with_standard(&root, "40", main, "", &extra, &options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
            verified_at(&root, &summary);
            let files = [(root.join("src/m.cpp"), 7, 7), (published(&root), by_clang, 50)];
            for (file, clang, by_gcc) in files {
                let value = code_at(standard, &root, oracle::oracle().link(), &file);
                assert_eq!(value, Some(clang), "{at}, Clang");
                if let Some(gcc) = &gcc {
                    let value = code_at(standard, &root, with_linker(gcc), &file);
                    assert_eq!(value, Some(by_gcc), "{at}, GCC");
                }
            }
        }
    }
}

/// `hit` takes a `K<long>` in the destination.
fn variable_order(tag: &str, variables: &str, [int, long]: [&str; 2]) {
    let dep = format!(
        "#pragma once
inline int n = 7;
{variables}int hit(...);
namespace acme {{ inline constexpr int hit(const K<long> &) {{ return 1; }} }}
"
    );
    let main = format!(
        "#include \"dep/dep.h\"
namespace legacy {{ struct E {{ int v; }}; }}
static_assert(requires(legacy::E e) {{ hit(e); }});
int *first = &{int};
int *second = &{long};
int main() {{ return n; }}
"
    );
    start_up_order(tag, &dep, &main, 50);
}

#[test]
fn known_wrong_a_static_member_that_is_instantiated_earlier_changes_the_value() {
    let variables = "template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> struct K { static constexpr int *p = &St<T>::v; char c[p ? 1 : 2]; };
";
    variable_order("member", variables, ["St<int>::v", "St<long>::v"]);
}

#[test]
fn known_wrong_a_variable_template_that_is_instantiated_earlier_changes_the_value() {
    let variables = "template <class T> int v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> auto touch() { return &v<T>; }
template <class T> struct K { char c[sizeof(touch<T>())]; };
";
    variable_order("template", variables, ["v<int>", "v<long>"]);
}

/// `touch` in the destination takes a `K<int>`. After the move the call finds
/// it and rejects it, and has to instantiate `K<int>` to do so. The call
/// itself selects the same function as before.
#[test]
fn known_wrong_a_rejected_candidate_that_instantiates_a_class_changes_the_value() {
    let dep = "#pragma once
inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
int touch(...);
namespace acme { int touch(const K<int> &); }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
static_assert(sizeof(touch(legacy::E{})) == 4);
int *b = &St<long>::v;
int *a = &St<int>::v;
int z = sizeof(K<int>);
int main() { return n; }
";
    start_up_order("rejected-candidate", dep, main, 50);
}

/// `touch` as in the test above, but `K<int>` defines the friend `flag`. The
/// image could evaluate `flag` where `pf` asks for that, and return 50. No code
/// runs at the start. Every mode published that image until the record of the
/// friends that an instantiation defines (WP-631). Now none publishes anything,
/// and with the engine the class stays for it.
#[test]
fn a_rejected_candidate_that_defines_a_friend_does_not_change_the_value() {
    let dep = "#pragma once
struct Tag {};
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int touch(...);
namespace acme { int touch(const K<int> &); }
inline int seven() { return 7; }
inline int fifty() { return 50; }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
static_assert(sizeof(touch(legacy::E{})) == 4);
int (*const pf)() = __builtin_constant_p(flag(Tag{})) ? fifty : seven;
int z = sizeof(K<int>);
int main() { return pf(); }
";
    for standard in ["c++20", "c++23"] {
        // The engine is first, so that its own row fails if it publishes.
        for mode in [&["--judged-control"][..], &["--site-ladders"], &[]] {
            let at = format!("rejected-candidate-friend-{standard}{}", mode.concat());
            let root = test_root(&at);
            let extra = [("dep/dep.h", dep)];
            let summary = run_with_standard(&root, "40", main, "", &extra, mode, standard);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(patch.is_empty(), "{at}: {patch}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{at}");
            assert!(format!("{summary:?}").contains("effects/injected-friend"), "{at}");
            if mode == ["--judged-control"] {
                let stay = "finding: SideEffectUnplaced: all of m.cpp: legacy::E";
                assert_eq!(causes(&root, &summary), [stay], "{at}");
            }
        }
    }
}

/// After the move, the call of `hit` has to look into `K<int>`, and that
/// instantiates `template` for the type `early`.
fn attribute_order(tag: &str, [early, template, main]: [&str; 3], by_clang: i32) {
    let dep = format!(
        "#pragma once
template <class T, class U> struct Second {{ using type = U; }};
template <class T> using Early = typename Second<T, {early}>::type;
{template}struct B {{ }};
constexpr int hit(const B &) {{ return 1; }}
namespace acme {{ constexpr int hit(const K<int> &) {{ return 1; }} }}
"
    );
    let main = format!(
        "#include \"dep/dep.h\"
namespace legacy {{ struct E : B {{ int v; }}; }}
int x = hit(legacy::E{{}}) * 0;
{main}"
    );
    start_up_order(tag, &dep, &main, by_clang);
}

#[test]
fn known_wrong_a_constructor_function_that_is_instantiated_earlier_changes_the_value() {
    let template = "inline int n = 7;
template <class T> __attribute__((constructor)) void run() { n = sizeof(T) == 4 ? 50 : 7; }
template <class T> auto touch() { return &run<T>; }
template <class T> struct K { char c[sizeof(touch<Early<T>>())]; };
";
    let main = "void (*first)() = &run<int>;
void (*second)() = &run<long>;
int size = sizeof(K<int>);
int main() { return n; }
";
    attribute_order("constructor", ["long", template, main], 50);
}

#[test]
fn known_wrong_a_destructor_function_that_is_instantiated_earlier_changes_the_value() {
    let template = "extern \"C\" void _exit(int);
template <class T> __attribute__((destructor)) void run() { _exit(sizeof(T) == 4 ? 7 : 50); }
template <class T> auto touch() { return &run<T>; }
template <class T> struct K { char c[sizeof(touch<Early<T>>())]; };
";
    let main = "void (*first)() = &run<long>;
void (*second)() = &run<int>;
int size = sizeof(K<int>);
int main() { return 0; }
";
    attribute_order("destructor", ["int", template, main], 50);
}

/// Clang 19 leaves the objects of the section where they were. GCC 14 does not.
#[test]
fn known_wrong_an_object_in_a_named_section_changes_its_place_with_gcc() {
    let template = "template <class T> struct St {
  __attribute__((section(\"regset\"), used)) static int v;
};
template <class T> int St<T>::v = sizeof(T) == 4 ? 7 : 50;
extern int __start_regset[];
template <class T> struct K { static constexpr int *p = &St<Early<T>>::v; char c[p ? 1 : 2]; };
";
    let main = "int *first = &St<int>::v;
int *second = &St<long>::v;
int size = sizeof(K<int>);
int main() { return __start_regset[0]; }
";
    attribute_order("section", ["long", template, main], 7);
}

/// KNOWN WRONG, not a wanted result (`spec/verify.md` section 8, names in
/// strings the toolchain resolves). The assembler name of `wk` is the mangled
/// name of `legacy::f`. The function moves, the string stays, and the linker
/// leaves the weak symbol at zero instead of failing.
#[test]
fn known_wrong_a_weak_assembler_name_of_a_moved_function_binds_nothing() {
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return 7; } }
extern int wk() __asm__(\"_ZN6legacy1fEv\") __attribute__((weak));
int main() { return wk ? wk() : 50; }
";
    wrong_value("weak-assembler-name", "#pragma once\n", main, 50);
}
