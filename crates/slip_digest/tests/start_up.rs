//! What a unit starts, and what its start-up leaves unproven
//! (`spec/landed/migrate/WP-631.md`): Kiln's facts of real parses, read by
//! `slip_digest::start_up`.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use std::collections::BTreeSet;

use slip_digest::map::with_input;
use slip_digest::start_up::{By, Init, StartUp, Why, constants, decides, start_up, why, without};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Outcome, Phase, Status};

/// Parses `text` at one standard: how that ended, and its start-up.
fn parse(text: &str, standard: &str, facts: bool) -> (Outcome, Option<Result<StartUp, String>>) {
    parse_with(text, "m.cpp", &[&format!("-std={standard}")], facts)
}

fn parse_with(
    text: &str,
    file: &str,
    given: &[&str],
    facts: bool,
) -> (Outcome, Option<Result<StartUp, String>>) {
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-digest-start-up")
        .unwrap()
        .canonicalized()
        .unwrap();
    std::fs::write(dir.join(file), text).unwrap();
    let in_c = file == "m.c";
    let mut argv = vec![if in_c { "clang" } else { "clang++" }];
    argv.extend(given);
    argv.extend(["-c", file]);
    let observer = Observer {
        id: Digest([5; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: if in_c { Language::C } else { Language::Cxx },
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut options = ParseOptions::default();
    options.start_up = facts;
    let rule = MigrateRule::parse("legacy", "acme").unwrap().to_key_rule();
    let rules = RuleTable::new(vec![rule]).unwrap();
    let (shard, read) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| start_up(input, &rules)).unwrap()
    })
    .unwrap();
    (shard.outcome, read)
}

/// The start-up of `text`, which has no error.
fn read_with(text: &str, standard: &str, facts: bool) -> Result<StartUp, String> {
    let (outcome, read) = parse(text, standard, facts);
    assert_eq!(outcome.status, Status::Ok, "{}\n{text}", outcome.message);
    let read = read.unwrap()?;
    let mut e = Encoder::new();
    read.encode(&mut e);
    let bytes = e.into_bytes();
    let mut d = Decoder::new(&bytes);
    assert_eq!(StartUp::decode(&mut d).unwrap(), read);
    d.finish().unwrap();
    Ok(read)
}

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// The instantiated variables of `text` that start, and how many others.
#[track_caller]
fn starts(text: &str, instantiated: &[&str], ordinary: u64) {
    for standard in STANDARDS {
        let read = read_with(text, standard, true).unwrap();
        assert_eq!(read.instantiated().collect::<Vec<_>>(), instantiated, "{standard}\n{text}");
        assert_eq!(read.ordinary(), ordinary, "{standard}\n{text}");
    }
}

/// `text` with `legacy` moved to `acme`, or `post`, against `text`.
#[track_caller]
fn compare(pre: &str, post: Option<&str>, expected: Option<&Why>) {
    let post = post.map_or_else(|| pre.replace("legacy", "acme"), str::to_owned);
    for standard in STANDARDS {
        let read = |text: &str| read_with(text, standard, true).unwrap();
        assert_eq!(
            why(&read(pre), &read(&post)).as_ref(),
            expected,
            "{standard}\n{pre}\n=>\n{post}"
        );
    }
}

#[test]
fn a_parse_without_the_facts_has_no_answer() {
    let e = read_with("int f(); int a=f();", "c++20", false).unwrap_err();
    assert_eq!(e, "the parse recorded no start-up facts");
}

const X: &str =
    "int f(); template<class T> struct X{ static int m; }; template<class T> int X<T>::m=";

#[test]
fn an_instantiated_definition_that_runs_something_starts() {
    starts(&format!("{X}f(); int u(){{ return X<int>::m; }}"), &["X<int>::m"], 0);
    starts(&format!("{X}f(); template struct X<int>;"), &["X<int>::m"], 0);
    // A template alone, and a member that nothing asks for.
    starts(&format!("{X}f(); X<int> x;"), &[], 0);
    starts("int f(); template<class T> int v=f(); int u(){ return v<int>; }", &["v<int>"], 0);
    starts(
        "int f(); template<class T> struct X{ static inline int m=f(); }; int u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
}

/// C has no dynamic initialization, and the front end records no facts there.
#[test]
fn a_c_unit_starts_nothing() {
    let text = "int a=3; int b; static int c=1; int *p=&a; int f(void){ static int d=2; return a+b+c+d+*p; }";
    for standard in ["c11", "c17", "c23"] {
        let (outcome, read) = parse_with(text, "m.c", &[&format!("-std={standard}")], true);
        assert_eq!(outcome.status, Status::Ok, "{standard}: {}", outcome.message);
        assert_eq!(read.unwrap().unwrap(), StartUp::default(), "{standard}");
        let (_, read) = parse_with(text, "m.c", &[&format!("-std={standard}")], false);
        assert_eq!(read.unwrap().unwrap_err(), "the parse recorded no start-up facts");
    }
    // The same lines in C++.
    starts("int f(); int a=f();", &[], 1);
}

/// An explicit specialization is written by a person, and a declaration of an
/// explicit instantiation leaves the definition to another unit.
#[test]
fn a_definition_written_in_the_source_or_made_elsewhere_is_not_instantiated_here() {
    starts(&format!("{X}f(); template<> int X<int>::m=f();"), &[], 1);
    starts(
        &format!("{X}f(); extern template struct X<int>; int u(){{ return X<int>::m; }}"),
        &[],
        0,
    );
    // Without a definition of the template, one has to come from elsewhere.
    starts(
        "template<class T> struct X{ static int m; }; int u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
}

/// The same where the initializer is instantiated here, to look for a
/// constant. An explicit instantiation definition after the declaration makes
/// this unit the one that defines it.
#[test]
fn a_constant_that_another_unit_defines_does_not_start_here() {
    let member = |ty: &str, init: &str, more: &str| {
        format!(
            "int f(); int& r(); template<class T> struct X{{ static {ty} m; }}; \
             template<class T> {ty} X<T>::m={init}; extern template struct X<int>; {more} \
             int u(){{ return X<int>::m; }}"
        )
    };
    for (ty, init) in [("int", "f()"), ("const int", "f()"), ("int&", "r()")] {
        starts(&member(ty, init, ""), &[], 0);
        starts(&member(ty, init, "template struct X<int>;"), &["X<int>::m"], 0);
    }
    let variable = |more: &str| {
        format!(
            "int f(); template<class T> const int v=f(); extern template const int v<int>; \
             {more} int u(){{ return v<int>; }}"
        )
    };
    starts(&variable(""), &[], 0);
    starts(&variable("template const int v<int>;"), &["v<int>"], 0);
}

#[test]
fn a_registered_destructor_starts_something() {
    const R: &str = "struct R{ constexpr R(){} ~R(); }; ";
    starts(&format!("{R}R a;"), &[], 1);
    starts(
        &format!(
            "{R}template<class T> struct X{{ static R m; }}; template<class T> R X<T>::m; \
             R* u(){{ return &X<int>::m; }}"
        ),
        &["X<int>::m"],
        0,
    );
}

/// A variable of a function gets its value at the first call, under its own
/// guard, also in an instantiated function. It has no place in the order.
#[test]
fn thread_local_variables_count_and_those_of_a_function_do_not() {
    starts("int f(); thread_local int a=f();", &[], 1);
    starts(
        "int f(); template<class T> struct X{ static thread_local int m; }; \
         template<class T> thread_local int X<T>::m=f(); int u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
    starts(
        "int f(); template<class T> int g(){ static int a=f(); thread_local int b=f(); \
         return a+b; } int u(){ static int c=f(); thread_local int d=f(); \
         return []{ static int e=f(); return e; }()+c+d+g<int>(); }",
        &[],
        0,
    );
}

#[test]
fn an_instantiated_variable_that_starts_with_another_is_order_sensitive() {
    let user = "namespace legacy{ inline int u(){ return X<int>::m; } } ";
    compare(&format!("{X}f(); {user} int a=f();"), None, Some(&Why::OrderSensitive));
    compare(&format!("{X}f(); {user} int b=X<long>::m;"), None, Some(&Why::OrderSensitive));
    // Alone, or with nothing instantiated.
    compare(&format!("{X}f(); {user}"), None, None);
    compare("int f(); namespace legacy{ int a=f(); int b=f(); }", None, None);
}

/// One image is enough.
#[test]
fn an_instantiated_start_in_one_image_is_a_finding() {
    let pre = format!("{X}f(); namespace legacy{{ struct E; }}");
    let post = format!("{X}f(); namespace acme{{ struct E; }} int u(){{ return X<int>::m; }}");
    compare(&pre, Some(&post), Some(&Why::OneImageOnly));
    compare(&post, Some(&pre), Some(&Why::OneImageOnly));
    // An undeclared constant is no answer to one that runs something.
    let constant = "template<class T> int v=3; ";
    let pre = format!("{constant}{pre} int u(){{ return v<int>; }}");
    let post = format!("{constant}{post}");
    compare(&pre, Some(&post), Some(&Why::OneImageOnly));
    compare(&post, Some(&pre), Some(&Why::OneImageOnly));
    let sensitive = format!("{post} int a=f();");
    compare(&pre, Some(&sensitive), Some(&Why::OrderSensitive));
    compare(&sensitive, Some(&pre), Some(&Why::OrderSensitive));
}

fn changed(names: &[&str]) -> Why {
    Why::NoLongerConstant(names.iter().map(|&n| n.to_owned()).collect())
}

/// An ordinary variable that is constant before the move and is not after it.
#[test]
fn a_variable_that_is_no_longer_constant_is_a_finding() {
    let f = "int f(); constexpr int g(){ return 1; } ";
    let pre = format!("{f}namespace legacy{{ struct E; int a=g(); int b=f(); }}");
    let post = format!("{f}namespace acme{{ struct E; int a=f(); int b=f(); }}");
    compare(&pre, Some(&post), Some(&changed(&["acme::a"])));
    // The twins: constant in both images, dynamic in both, and the way back.
    compare(&pre, None, None);
    compare(&post.replace("acme", "legacy"), None, None);
    compare(&post, Some(&pre), None);
}

/// Two instantiated variables change places. One starts in each image, so
/// neither has an order.
#[test]
fn a_swap_of_what_starts_is_a_finding() {
    let swap = |starting: &str| {
        format!(
            "int f(); template<bool> struct P{{ int v; }}; template<> struct P<true>{{ int v=f(); }}; \
             template<class T> struct X{{ static P<sizeof(T)==sizeof({starting})> m; }}; \
             template<class T> P<sizeof(T)==sizeof({starting})> X<T>::m; \
             namespace legacy{{ struct E; }} int u(){{ return X<int>::m.v+X<char>::m.v; }}"
        )
    };
    compare(
        &swap("int"),
        Some(&swap("char").replace("legacy", "acme")),
        Some(&changed(&["X<char>::m"])),
    );
    compare(&swap("int"), None, None);
}

/// The value of an initializer that asks whether it is evaluated as a
/// constant.
const ASKS: &str = "int r(); constexpr int f(int){ return __builtin_is_constant_evaluated()?30:55; } \
     constexpr int g(int i){ return i?r():f(0); } ";

/// A variable of a function that was constant gives another value at its first
/// call when it is not, so it is asked too. It is matched in its own function.
#[test]
fn a_variable_of_a_function_that_is_no_longer_constant_is_a_finding() {
    for storage in ["static", "static thread_local", "thread_local", "static const"] {
        let pre = format!(
            "{ASKS}namespace legacy{{ struct E; inline int o(){{ {storage} int v=g(0); return v; }} \
             inline int p(){{ {storage} int v=g(1); return v; }} }}"
        );
        let post = pre.replace("legacy", "acme").replace("v=g(0)", "v=g(1)");
        compare(&pre, Some(&post), Some(&changed(&["acme::o()::v"])));
        compare(&pre, None, None);
        // The way back, and one that only the post-image has.
        compare(&post, Some(&pre), None);
        let only_o = pre.split_once("inline int p").unwrap().0.to_owned() + "}";
        compare(&only_o, Some(&pre), None);
    }
    // The second of a name in one function, and one of a lambda.
    let two = |i: u8| {
        format!(
            "{ASKS}inline int o(){{ {{ static int v=g(1); }} {{ static int v=g({i}); return v; }} }}"
        )
    };
    compare(&two(0), Some(&two(1)), Some(&changed(&["o()::v"])));
    // Of three, each answers for itself.
    let three = format!(
        "{ASKS}namespace legacy{{ inline int o(){{ {{ static int v=g(0); }} \
         {{ static int v=g(1); }} {{ static int v=g(0); return v; }} }} }}"
    );
    compare(&three, None, None);
    let lambda = |i: u8| {
        format!(
            "{ASKS}template<class T> int t(){{ return []{{ static int v=g(sizeof(T)*{i}); return v; }}(); }} \
             int u(){{ return t<int>(); }}"
        )
    };
    compare(&lambda(0), Some(&lambda(0)), None);
    for standard in STANDARDS {
        let read = |i| read_with(&lambda(i), standard, true).unwrap();
        let Some(Why::NoLongerConstant(names)) = why(&read(0), &read(1)) else { panic!() };
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].contains("::operator()()") && names[0].ends_with("::v"), "{names:?}");
    }
}

/// An `extern` declaration in a function is no definition. The one that
/// follows outside the function starts, as without the declaration.
#[test]
fn a_definition_after_an_extern_declaration_in_a_function_starts() {
    for before in [
        "int g(){ extern int a; return a; } int a=f();",
        "int g(){ return []{ extern int a; return a; }(); } int a=f();",
        "int g(){ { extern int a; return a; } } int a=f();",
        "template<class T> int g(){ extern int a; return a; } int h(){ return g<int>(); } int a=f();",
        "namespace p{ int g(){ extern int a; return a; } int a=f(); }",
        "int g(){ extern thread_local int a; return a; } thread_local int a=f();",
        // The twin: declared in the function after the definition.
        "int a=f(); int g(){ extern int a; return a; }",
    ] {
        starts(&format!("int f(); {before}"), &[], 1);
        starts(&format!("{X}f(); {before} int u(){{ return X<int>::m; }}"), &["X<int>::m"], 1);
    }
    starts("int f(); int g(){ extern int a; return a; }", &[], 0);
    // It keeps its counterpart, also when its name moves.
    let moved = "int f(); namespace legacy{ int g(){ extern int a; return a; } int a=f(); }";
    compare(moved, None, None);
}

/// The destructor of a variable that was constant runs in both images. Its
/// value is still no longer constant.
#[test]
fn a_registered_destructor_does_not_hide_that_a_value_is_no_longer_constant() {
    let x = |i: u8| {
        format!(
            "{ASKS}struct R{{ int v; constexpr R(int i):v(i){{}} ~R(); }}; R a=g({i}); R b=g(1);"
        )
    };
    compare(&x(0), Some(&x(1)), Some(&changed(&["a"])));
    compare(&x(0), None, None);
}

/// A variable that ran nothing, whatever it is declared, and gets a
/// destructor that runs.
#[test]
fn a_constant_that_gets_a_destructor_is_no_longer_one() {
    const R: &str = "struct R{ constexpr R(int){} ~R(); }; struct P{ constexpr P(int){} }; ";
    for declared in ["", "const "] {
        let a = |ty: &str| format!("{R}{declared}{ty} a(1);");
        compare(&a("P"), Some(&a("R")), Some(&changed(&["a"])));
        compare(&a("R"), Some(&a("P")), None);
        compare(&a("P"), None, None);
    }
}

/// Whether the finding is there only for a constant that is not declared one.
#[test]
fn a_finding_says_whether_an_undeclared_constant_decides() {
    let read = |text: &str| read_with(text, "c++20", true).unwrap();
    let decided = |text: &str| decides(&read(text), &read(text), By::Undeclared);
    let u = "int u(){ return X<int>::m+X<long>::m; }";
    assert!(decided(&format!("{X}3; {u}")));
    assert!(decided(&format!("{X}3; int a=f(); int u(){{ return X<int>::m; }}")));
    assert!(!decided(&format!("{X}f(); {u}")));
    assert!(!decided(&format!("{X}f(); int a=f(); int u(){{ return X<int>::m; }}")));
    assert!(!decided(&format!("{X}3; int u(){{ return X<int>::m; }}")), "no finding");
}

/// A constant that nothing demands counts, but has run nothing. So a
/// destructor that comes to it is a start in one image only.
#[test]
fn an_undeclared_constant_that_gains_a_destructor_is_a_finding() {
    let text = |destructor: &str| {
        format!(
            "struct R{{ int v; constexpr R(int i):v(i){{}} {destructor} }}; \
             template<class T> struct Y{{ static R m; }}; template<class T> R Y<T>::m=3; \
             int u(){{ return Y<int>::m.v; }}"
        )
    };
    compare(&text(""), Some(&text("~R(){}")), Some(&Why::OneImageOnly));
}

/// A function that runs at start-up or exit counts where the unit defines it,
/// used or not. One declaration can lack the attribute.
#[test]
fn a_function_that_runs_by_itself_starts() {
    let c = "__attribute__((constructor))";
    for attribute in [c, "__attribute__((destructor))", "[[gnu::constructor(200)]]"] {
        starts(&format!("{attribute} void c(){{}}"), &[], 1);
        starts(
            &format!("template<class T> {attribute} void c(){{}} void u(){{ c<int>(); }}"),
            &["c<int>()"],
            0,
        );
    }
    for ordinary in [
        format!("{c} void c(); void c(){{}}"),
        format!("{c} static void c(){{}}"),
        format!("{c} inline void c(){{}}"),
        format!("struct S{{ {c} static void c(){{}} }};"),
        format!("struct S{{ {c} static void c(); }}; void S::c(){{}}"),
        format!("void u(){{ struct S{{ {c} static void c(){{}} }}; }}"),
        format!("template<class T> {c} void c(); template<> {c} void c<int>(){{}}"),
        // An explicit specialization takes the attribute of the template.
        format!("template<class T> {c} void c(){{}} template<> void c<int>(){{}}"),
        format!(
            "template<class T> struct M{{ {c} static void c(){{}} }}; template<> void M<int>::c(){{}}"
        ),
    ] {
        starts(&ordinary, &[], 1);
    }
    for (instantiated, name) in [
        (
            format!(
                "template<class T> {c} void c(); template<class T> void c(){{}} void u(){{ c<int>(); }}"
            ),
            "c<int>()",
        ),
        (
            format!(
                "template<class T> void c(); template<class T> {c} void c(){{}} void u(){{ c<int>(); }}"
            ),
            "c<int>()",
        ),
        (format!("template<class T> {c} void c(){{}} constexpr auto p=&c<int>;"), "c<int>()"),
        (format!("template<class T> {c} void c(){{}} template void c<int>();"), "c<int>()"),
        (
            format!(
                "template<class T> {c} void c(){{}} extern template void c<int>(); template void c<int>();"
            ),
            "c<int>()",
        ),
        (
            format!("template<class T> {c} auto c(){{ return 1; }} using U=decltype(c<int>());"),
            "c<int>()",
        ),
        (
            format!(
                "template<class T> struct M{{ {c} static void c(){{}} }}; void u(){{ M<int>::c(); }}"
            ),
            "M<int>::c()",
        ),
        (
            format!(
                "template<class T> struct M{{ {c} static void c(); }}; template<class T> void M<T>::c(){{}} void u(){{ M<int>::c(); }}"
            ),
            "M<int>::c()",
        ),
        (
            format!(
                "template<class T> struct M{{ {c} friend void c(M){{}} }}; void u(){{ c(M<int>()); }}"
            ),
            "c(M<int>)",
        ),
    ] {
        starts(&instantiated, &[name], 0);
    }
    // Not defined here, or nothing asks for it.
    for nothing in [
        format!("{c} void c(); void u(){{ c(); }}"),
        format!("template<class T> {c} void c(); void u(){{ c<int>(); }}"),
        format!("template<class T> {c} void c(){{}}"),
        format!("template<class T> {c} void c(){{}} using U=decltype(c<int>());"),
        format!(
            "template<class T> {c} void c(){{}} extern template void c<int>(); void u(){{ c<int>(); }}"
        ),
        format!(
            "template<class T> {c} inline void c(){{}} extern template void c<int>(); void u(){{ c<int>(); }}"
        ),
        "void c(){}".to_owned(),
    ] {
        starts(&nothing, &[], 0);
    }
}

/// It counts as a variable does, in the order and by itself.
#[test]
fn a_function_that_runs_by_itself_makes_a_finding() {
    let c = "template<class T> __attribute__((constructor)) void c(){} ";
    let use_c = |more: &str| format!("int f(); {c}{more} void u(){{ c<int>(); }}");
    let order = Some(&Why::OrderSensitive);
    compare(&use_c(""), None, None);
    compare(&use_c("int a=f();"), None, order);
    compare(&use_c("__attribute__((destructor)) void d(){}"), None, order);
    compare(&use_c("void v(){ c<long>(); }"), None, order);
    // An ordinary one is another start beside a variable.
    let x = format!("{X}f(); __attribute__((constructor)) void c(){{}}");
    compare(&format!("{x} int u(){{ return X<int>::m; }}"), None, order);
    compare(&x, None, None);
    compare(&format!("int f(); {c}"), Some(&use_c("")), Some(&Why::OneImageOnly));
    compare(&use_c(""), Some(&format!("int f(); {c}")), Some(&Why::OneImageOnly));
    // It runs, so a constant that nothing demands is no counterpart.
    let constant = format!("{X}3; int u(){{ return X<int>::m; }}");
    compare(&constant, Some(&use_c("")), Some(&Why::OneImageOnly));
    // It keeps its counterpart when its name moves, and a new one has none.
    let moved = "namespace legacy{ __attribute__((constructor)) void c(){} }";
    compare(moved, None, None);
    compare("", Some(moved), Some(&changed(&["legacy::c()"])));

    let read = |text: &str| read_with(text, "c++20", true).unwrap();
    let decided = |text: &str, by: By| decides(&read(text), &read(text), by);
    let beside = use_c("int a=f();");
    assert!(decided(&beside, By::Function) && !decided(&beside, By::Undeclared));
    let undeclared = format!("{X}3; {c}int u(){{ c<int>(); return X<int>::m; }}");
    assert!(decided(&undeclared, By::Function) && decided(&undeclared, By::Undeclared));
    let without = format!("{X}f(); int a=f(); {c}int u(){{ c<int>(); return X<int>::m; }}");
    assert!(!decided(&without, By::Function));
}

/// A person names the template or its member, for all instantiations at once.
/// One that starts for another reason, in either image, is no constant.
#[test]
fn a_constant_is_named_by_what_it_was_instantiated_from() {
    let text = "int f(); namespace legacy{ struct E{};
        template<class T> struct X{ static const int m; struct I{ static int i; };
          template<class U> static int t; };
        template<class T> const int X<T>::m=sizeof(T); template<class T> int X<T>::I::i=3;
        template<class T> template<class U> int X<T>::t=3;
        template<class T> struct X<T*>{ static int m; }; template<class T> int X<T*>::m=3;
        template<class T> int v=3; template<class T> int w=sizeof(T)==1?3:f(); int o=f(); }
        using namespace legacy;
        int u(){ return X<E>::m+X<int>::m+X<E>::I::i+X<E>::t<int>+X<int*>::m+v<E>+w<E>+w<int>+o; }";
    for standard in STANDARDS {
        let pre = read_with(text, standard, true).unwrap();
        let post = read_with(&text.replace("legacy", "acme"), standard, true).unwrap();
        let found = constants(&pre, &post);
        let named: BTreeSet<&str> = found.values().map(String::as_str).collect();
        let expected = [
            "legacy::X::I::i",
            "legacy::X::m",
            "legacy::X::t",
            "legacy::X<type-parameter-0-0 *>::m",
            "legacy::v",
        ];
        assert_eq!(named.iter().copied().collect::<Vec<_>>(), expected, "{standard}");
        assert_eq!(found.len(), named.len(), "one key in both images");
        let after: BTreeSet<String> = constants(&post, &post).into_values().collect();
        assert_eq!(after, named.iter().map(|n| n.replace("legacy", "acme")).collect());

        let m = found.iter().find(|(_, n)| *n == "legacy::X::m").map(|(k, _)| *k).unwrap();
        let left = |s: &StartUp| without(s, &[m].into()).starts.len();
        assert_eq!([left(&pre), left(&post)], [pre.starts.len() - 2, post.starts.len() - 2]);
        let all = found.into_keys().collect();
        let rest = without(&pre, &all);
        assert_eq!(rest.starts.iter().filter(|v| v.by == By::Undeclared).count(), 1, "w<E>");
        assert_eq!(rest.starts.len(), 3, "w<E>, w<int> and o");
    }
    // It runs after the move only.
    let read = |init: &str| {
        read_with(&format!("{X}{init}; int u(){{ return X<int>::m; }}"), "c++20", true).unwrap()
    };
    let (constant, runs) = (read("3"), read("f()"));
    assert_eq!(constants(&constant, &constant).len(), 1);
    assert_eq!(constants(&constant, &runs).len(), 0);
    assert_eq!(constants(&runs, &constant).len(), 0);
}

/// A name of the moved namespace is the same variable, also as a template
/// argument. One that stays, and one that was in the
/// destination already, keep their own.
#[test]
fn a_moved_variable_answers_for_itself() {
    compare("int f(); namespace legacy{ struct E{}; int a=f(); }", None, None);
    compare(
        &format!(
            "{X}f(); namespace legacy{{ struct E{{}}; }} int u(){{ return X<legacy::E>::m; }}"
        ),
        None,
        None,
    );
    let g = "int f(); constexpr int g(){ return 1; } ";
    let pre =
        format!("{g}namespace acme{{ int a=f(); }} namespace legacy{{ int a=g(); int c=f(); }}");
    let post =
        format!("{g}namespace acme{{ int a=f(); int c=f(); }} namespace legacy{{ int a=f(); }}");
    compare(&pre, Some(&post), Some(&changed(&["legacy::a"])));
}

/// `EarlyStatic` before and a dynamic initialization after is a change.
#[test]
fn an_early_value_that_becomes_dynamic_is_a_finding() {
    let pre = "int f(); int g; namespace legacy{ struct E; long a=(long)&g; int b=f(); }";
    let post = "int f(); int g; namespace acme{ struct E; long a=f(); int b=f(); }";
    compare(pre, Some(post), Some(&changed(&["acme::a"])));
}

/// Of two variables that the rule makes one, the one of the same key answers.
#[test]
fn the_variable_of_the_same_key_answers_first() {
    // The rule is legacy -> acme; `acme` sorts first. A constant acme::a, a dynamic legacy::a.
    let g = "int f(); constexpr int g(){ return 1; } ";
    let pre = format!("{g}namespace legacy{{ int a=f(); }} namespace acme{{ int a=g(); }}");
    let post = format!("{g}namespace legacy{{ int a=f(); }} namespace acme{{ int a=f(); }}");
    compare(&pre, Some(&post), Some(&changed(&["acme::a"])));
    let pre = format!("{g}namespace legacy{{ int a=g(); }} namespace acme{{ int a=f(); }}");
    compare(&pre, Some(&post), Some(&changed(&["legacy::a"])));
}

/// A variable of a function answers for the one of its function and name.
#[test]
fn a_variable_of_a_function_is_matched_by_its_function_and_its_name() {
    let pre = format!(
        "{ASKS}namespace legacy{{ struct E; inline int a(){{ static int v=g(1); return v; }} inline int b(){{ static int v=g(0); return v; }} }}"
    );
    let post = format!(
        "{ASKS}namespace acme{{ struct E; inline int b(){{ static int v=g(1); return v; }} }}"
    );
    compare(&pre, Some(&post), Some(&changed(&["acme::b()::v"])));
    let pre =
        format!("{ASKS}inline int o(){{ static int a=g(1); static int b=g(0); return a+b; }}");
    let post = format!("{ASKS}inline int o(){{ static int b=g(1); return b; }}");
    compare(&pre, Some(&post), Some(&changed(&["o()::b"])));
}

/// An explicit specialization in a class template, and one of a member of a
/// class that is a template itself: what each was made from has an end.
#[test]
fn the_pattern_of_a_specialization_in_a_template_is_found() {
    let last = |text: &str| {
        let read = read_with(text, "c++20", true).unwrap();
        read.starts.iter().map(|v| (v.name.clone(), v.instantiated)).collect::<Vec<_>>()
    };
    let class = "int f(); template<class T> struct O{ template<class U> static inline int m=3; \
                 template<> inline int m<int> =f(); };";
    assert_eq!(last(&format!("{class} int u(){{ return O<char>::m<int>; }}")).len(), 1);
    let own = "int f(); template<class T> struct A{ template<class U> struct B{ static int m; }; }; \
               template<> template<class U> struct A<int>::B{ static inline int m=f(); }; \
               int u(){ return A<int>::B<char>::m; }";
    assert_eq!(last(own), [("A<int>::B<char>::m".to_owned(), true)]);
}

/// What is only declared does not start; what Kiln could not decide does.
#[test]
fn a_declaration_does_not_start_and_an_undecided_one_does() {
    let user = "namespace legacy{ inline int u(){ return X<int>::m; } } ";
    compare(&format!("{X}f(); extern int e; {user}"), None, None);
    starts(&format!("{X}f(); extern int e; {user}"), &["X<int>::m"], 0);
    let steps = "constexpr int s(int n){ int r=0; for(int i=0;i<n;++i) r+=i&1; return r; } ";
    starts(&format!("{steps}int a=s(30000000);"), &[], 1);
}

/// The same at a limit that the command sets.
#[test]
fn an_initializer_that_reached_the_limit_of_the_command_starts() {
    let turns = "constexpr int s(int n){ int r=0; for(int i=0;i<n;++i) r+=i&1; return r; } ";
    let member = "constexpr int f(){ return s(1000); } template<class T> struct X{ static int m; }; \
         template<class T> int X<T>::m=f(); int u(){ return X<int>::m; }";
    for (text, instantiated, ordinary) in [
        (format!("{turns}int a=s(1000);"), vec![], 1),
        (format!("{turns}{member}"), vec!["X<int>::m"], 0),
    ] {
        for standard in STANDARDS {
            let given = [&*format!("-std={standard}"), "-fconstexpr-steps=100"];
            let (outcome, read) = parse_with(&text, "m.cpp", &given, true);
            assert_eq!(outcome.status, Status::Ok, "{}", outcome.message);
            let read = read.unwrap().unwrap();
            assert_eq!(read.instantiated().collect::<Vec<_>>(), instantiated, "{standard}\n{text}");
            assert_eq!(read.ordinary(), ordinary, "{standard}\n{text}");
            assert!(read.starts.iter().all(|v| v.by == By::Runs), "{standard}\n{text}");
        }
    }
    // Within the limit it is a constant that nothing demands.
    for standard in STANDARDS {
        let read = read_with(&format!("{turns}int a=s(1000);"), standard, true).unwrap();
        assert_eq!(read.starts.iter().map(|v| v.by).collect::<Vec<_>>(), [By::Undeclared]);
    }
}

/// A compiler may give the value early and need not ([basic.start.static]/3).
#[test]
fn an_early_value_that_is_no_constant_expression_starts() {
    starts("int* a=reinterpret_cast<int*>(0x1000);", &[], 1);
    starts(
        "template<class T> struct X{ static int* m; }; \
         template<class T> int* X<T>::m=reinterpret_cast<int*>(0x1000); \
         int* u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
    // Neither is an undeclared constant: these two starts alone make a finding.
    for standard in STANDARDS {
        let text = "int* a=reinterpret_cast<int*>(0x1000); template<class T> struct X{ static int* m; }; \
             template<class T> int* X<T>::m=reinterpret_cast<int*>(0x1000); \
             int* u(){ return X<int>::m; }";
        let read = read_with(text, standard, true).unwrap();
        let found: Vec<_> = read.starts.iter().map(|v| (v.init, v.by)).collect();
        assert_eq!(found, [(Init::Early, By::Runs); 2], "{standard}");
        assert!(!decides(&read, &read, By::Undeclared), "{standard}");
    }
}

/// What stands in a template or in a partial specialization is a pattern, and
/// has no start-up of its own.
#[test]
fn a_pattern_does_not_start() {
    let used = [&["X<int *>::m"][..], &[]];
    for (user, instantiated) in ["int u(){ return X<int*>::m; }", ""].into_iter().zip(used) {
        starts(
            &format!(
                "int f(); template<class T> struct X; \
                 template<class T> struct X<T*>{{ static int m; }}; \
                 template<class T> int X<T*>::m=f(); {user}"
            ),
            instantiated,
            0,
        );
    }
    starts("int f(); template<class T> int v=f(); template<class T> int v<T*> =f();", &[], 0);
    starts(
        "int f(); template<class T> struct X{ struct I{ static int m; }; }; \
         template<class T> int X<T>::I::m=f(); int u(){ return X<int>::I::m; }",
        &["X<int>::I::m"],
        0,
    );
}

/// A constant whose evaluation reaches the step limit is no longer constant.
#[test]
fn a_constant_that_becomes_undecided_is_no_longer_constant() {
    let steps = "constexpr int s(int n){ int r=0; for(int i=0;i<n;++i) r+=i&1; return r; } ";
    let pre = format!("{steps}inline int o(){{ static int v=s(3); return v; }}");
    let post = pre.replace("s(3)", "s(30000000)");
    compare(&pre, Some(&post), Some(&changed(&["o()::v"])));
}

/// g++ gives some values at run time that Kiln and clang call constant. So an
/// instantiated definition starts unless the program demands a constant.
#[test]
fn an_instantiated_constant_starts_unless_it_is_declared_one() {
    let use_m = "int u(){ return X<int>::m; }";
    starts(&format!("{X}3; {use_m}"), &["X<int>::m"], 0);
    starts("template<class T> int v=3; int u(){ return v<int>; }", &["v<int>"], 0);
    // g++ divides at run time.
    starts("template<class T> double v=1.0/0.0; double u(){ return v<int>; }", &["v<int>"], 0);
    // The keyword is on any one of the declarations.
    for class in [
        "static constexpr int m=3; };",
        "static const int m; }; template<class T> constexpr int X<T>::m=3;",
    ] {
        starts(
            &format!("template<class T> struct X{{ {class} const int* u(){{ return &X<int>::m; }}"),
            &[],
            0,
        );
    }
    starts("template<class T> constexpr int v=3; const int* u(){ return &v<int>; }", &[], 0);
    starts(
        "template<class T> int v=3; template<class T> constexpr int v<T*> =3; \
         const int* u(){ return &v<int*>; }",
        &[],
        0,
    );
    starts(
        "template<class T> int v=3; template<class T> int v<T*> =3; int u(){ return v<int*>; }",
        &["v<int *>"],
        0,
    );
    // An explicit specialization is ordinary, and the same holds for it.
    starts(&format!("{X}3; template<> int X<int>::m=3; {use_m}"), &[], 1);
}

/// `ordinary` beside one instantiated start: how many others start.
#[track_caller]
fn beside(standards: &[&str], ordinary: &str, count: u64) {
    let text = format!("{X}f(); int u(){{ return X<int>::m; }} {ordinary}");
    for standard in standards {
        for quiet in [&[][..], &["-w"]] {
            let standard = format!("-std={standard}");
            let given = [&[&*standard], quiet].concat();
            let (outcome, read) = parse_with(&text, "m.cpp", &given, true);
            assert_eq!(outcome.status, Status::Ok, "{}\n{text}", outcome.message);
            let read = read.unwrap().unwrap();
            assert_eq!(read.instantiated().collect::<Vec<_>>(), ["X<int>::m"], "{given:?}\n{text}");
            assert_eq!(read.ordinary(), count, "{given:?}\n{text}");
            assert_eq!(
                why(&read, &read),
                (count > 0).then_some(Why::OrderSensitive),
                "{given:?}\n{text}"
            );
        }
    }
}

const FROM_20: [&str; 2] = ["c++20", "c++23"];

/// A constructor that asks whether it is evaluated as a constant, as
/// `std::string_view` does with `char_traits::length`.
const ASKED: &str = "struct S{ const char* p; int n; \
     constexpr S(const char* s): p(s), n(__builtin_is_constant_evaluated() ? 1 : 2){} }; \
     struct R{ S s; int i; }; ";

/// A compiler can run an ordinary constant too. g++ 13 and 14 run each of
/// these at start-up, and Kiln finds all but the second constant.
#[test]
fn an_ordinary_constant_that_gxx_runs_starts_unless_it_is_declared_one() {
    // A table of objects that ask, one row of it, and with a given size.
    for ty in ["S", "R", "const S", "const R", "static const R"] {
        for size in ["", "2"] {
            let rows = if ty.ends_with('R') { "{\"a\",1},{\"b\",2}" } else { "\"a\",\"b\"" };
            beside(&STANDARDS, &format!("{ASKED}{ty} t[{size}]={{{rows}}};"), 1);
        }
    }
    beside(&STANDARDS, &format!("{ASKED}constexpr R t[]={{{{\"a\",1}}}};"), 0);
    beside(&FROM_20, &format!("{ASKED}constinit R t[]={{{{\"a\",1}}}};"), 0);
    beside(&STANDARDS, "int m=f(); constexpr int k=__builtin_constant_p(3) ? 6 : 7;", 1);
    beside(&FROM_20, "int m=f(); constinit int k=__builtin_constant_p(3) ? 6 : 7;", 1);
    // Not finite, and more than 262144 turns of a loop.
    beside(&STANDARDS, "double d=1.0/0.0;", 1);
    let turns = "constexpr int s(int n){ int r=0; for(int i=0;i<n;++i) r+=i&1; return r; } ";
    beside(&STANDARDS, &format!("{turns}int a=s(300000);"), 1);
    beside(&STANDARDS, "extern const int k; int a=k; constexpr int k=7;", 1);
}

/// Every compiler runs `k`, because it has read `m` before `v` has a value.
/// Kiln finds `k` constant, in the first form only without warnings. `m` and
/// `v` start too, so the names are asked, not only their number.
#[test]
fn a_start_that_kiln_calls_constant_is_counted_by_itself() {
    let k = "__builtin_constant_p(m) ? 6 : f()";
    for read in ["m+1", "m"] {
        for (last, name) in [
            (format!("int k={k};"), "k"),
            (format!("struct O{{ static const int k; }}; const int O::k={k};"), "O::k"),
            (format!("template<class T> int k={k}; int w(){{ return k<int>; }}"), "k<int>"),
        ] {
            let text = format!(
                "{X}f(); int u(){{ return X<int>::m; }} extern const int v; \
                 static const int m=v+1; int h(){{ return {read}; }} extern const int v=4; {last}"
            );
            for standard in STANDARDS {
                for quiet in [&[][..], &["-w"], &["-Werror", "-Wno-error"]] {
                    let standard = format!("-std={standard}");
                    let given = [&[&*standard], quiet].concat();
                    let (outcome, found) = parse_with(&text, "m.cpp", &given, true);
                    assert_eq!(outcome.status, Status::Ok, "{}\n{text}", outcome.message);
                    let found = found.unwrap().unwrap();
                    let names: BTreeSet<&str> = found.starts.iter().map(|v| &*v.name).collect();
                    assert_eq!(names, ["X<int>::m", "v", "m", name].into(), "{given:?}\n{text}");
                }
            }
        }
    }
}

/// Too low with GCC: g++ 13 and 14 do not find `k` constant, give no error for
/// a template, and start it. clang++ 19 does not.
#[test]
fn known_limit_a_constant_in_the_class_that_gxx_runs() {
    let turns = "constexpr int s(int n){ int r=0; for(int i=0;i<n;++i) r+=i&1; return r; } ";
    let class = "template<class T> struct K{ static const int k=s(300000); }; \
         template<class T> const int K<T>::k; const int* w(){ return &K<int>::k; }";
    beside(&STANDARDS, &format!("{turns}{class}"), 0);
}

/// A class without a constructor of its own, whose member has a value in the
/// class: `a` runs what that value calls. With a constant there it runs nothing.
#[test]
fn a_member_value_that_calls_something_starts() {
    for (value, init, by) in [("e()", Init::Runs, By::Runs), ("3", Init::Constant, By::Undeclared)]
    {
        let text = format!("int e(); struct G{{ int f={value}; }}; static G a{{}};");
        for standard in STANDARDS {
            let read = read_with(&text, standard, true).unwrap();
            let found: Vec<_> = read.starts.iter().map(|v| (&*v.name, v.init, v.by)).collect();
            assert_eq!(found, [("a", init, by)], "{standard}\n{text}");
        }
    }
}

/// The front end looks at `a` where it is defined (Kiln WP-5584), and not when
/// the unit has ended. Without optimization, a compiler that looks at `a` itself
/// starts it too. Seen in the
/// objects of g++ 13, g++ 14, clang++ 19 and clang++ 22, at C++17, 20 and 23:
///
/// | program | g++ -O0 | g++ -O2 | clang++ -O0 | clang++ -O2 |
/// |---|---|---|---|---|
/// | `e` | starts | starts | starts | no |
/// | `static`, `k` | starts | starts | no | no |
/// | `k` | starts | starts | starts | no |
///
/// g++ with -O2 drops a static `a` that nothing reads, and its start with it.
#[test]
fn a_value_that_is_constant_only_later_in_the_unit_runs() {
    for (init, text) in [
        (
            Init::Runs,
            "constexpr int e(); static int a=e(); constexpr int e(){ return 7; } int u(){ return a; }",
        ),
        (Init::Early, "extern const int k; static int a=k; const int k=7; int u(){ return a; }"),
        (Init::Runs, "extern const int k; int a=k; const int k=7;"),
    ] {
        for standard in STANDARDS {
            let read = read_with(text, standard, true).unwrap();
            let a = read.starts.iter().find(|v| v.name == "a").unwrap();
            assert_eq!((a.init, a.by), (init, By::Runs), "{standard}\n{text}");
        }
    }
}

/// `argument` as the default argument of a function outside every template,
/// beside an instantiated `Y<int>::m` that starts: whether `X<int>::m` counts.
#[track_caller]
fn default_argument(function: &str, counts: bool) {
    let text = format!(
        "int f(); template<class T> struct X{{ static int m; }}; template<class T> int X<T>::m=f(); \
         template<class T> int g(){{ return X<T>::m; }} \
         struct G{{ int v; template<class T> G(T a): v(a+X<T>::m){{}} }}; \
         template<class T> struct Y{{ static int m; }}; template<class T> int Y<T>::m=f(); \
         int u(){{ return Y<int>::m; }} {function}"
    );
    let names: &[&str] = if counts { &["X<int>::m", "Y<int>::m"] } else { &["Y<int>::m"] };
    starts(&text, names, 0);
    for standard in STANDARDS {
        let read = read_with(&text, standard, true).unwrap();
        assert_eq!(why(&read, &read), counts.then_some(Why::OrderSensitive), "{text}");
    }
}

/// Too low with GCC: no call takes the default argument, and g++ 13 and 14
/// instantiate and start `X<int>::m` all the same. clang++ 19 does not.
#[test]
fn known_limit_a_default_argument_that_no_call_takes() {
    for function in [
        "void h(G a=G(1));",
        "void h(int a=g<int>());",
        "struct S{ void h(G a=G(1)); };",
        "struct S{ S(int a=g<int>()); };",
    ] {
        default_argument(function, false);
    }
}

/// Too low with GCC: g++ 13 and 14 define and start `X<int>::m` for an operand
/// that nothing evaluates, clang++ 19 does not.
#[test]
fn known_limit_a_member_named_in_typeid() {
    let typeid = |operand: &str| {
        format!(
            "namespace std{{ class type_info; }} {X}f(); \
             const std::type_info& u(){{ return typeid({operand}); }}"
        )
    };
    starts(&typeid("X<int>::m"), &[], 0);
    starts(&typeid("X<int>"), &[], 0);
    // Where it is evaluated too, it counts.
    starts(&format!("{} int v(){{ return X<int>::m; }}", typeid("X<int>::m")), &["X<int>::m"], 0);
}

/// Too low with GCC, for an array whose bound its definition gives: g++ 14
/// defines and starts `X<int>::m` for each, g++ 13 only for the first, clang++
/// 19 for none.
#[test]
fn known_limit_an_array_named_where_nothing_evaluates_it() {
    let array = "int f(); template<class T> struct X{ static int m[]; }; \
                 template<class T> int X<T>::m[]={f(),2};";
    for user in [
        "decltype(X<int>::m)* q();",
        "using A=decltype(&X<int>::m);",
        "bool b(){ return noexcept(X<int>::m[0]); }",
    ] {
        starts(&format!("{array} {user}"), &[], 0);
    }
}

/// One too many with g++, the safe side: clang++ 19 and 22 start `X<int>::m`, g++ 13 and 14 do
/// not. It was one too few with clang until WP-802: Kiln WP-5674 instantiates a variable where
/// its use counts.
#[test]
fn known_limit_a_member_named_by_a_default_template_argument() {
    let user = "template<class T> constexpr int g(){ return &X<T>::m!=nullptr; } \
                template<class T,int N=g<int>()> struct Y{};";
    starts(&format!("{X}f(); {user}"), &["X<int>::m"], 0);
}

/// Too low with GCC without optimization: g++ 13 and 14 write a function that
/// goes over `r` at start-up, and with -O2 none. clang++ 19 writes none.
#[test]
fn known_limit_an_array_whose_elements_are_left_as_they_are() {
    let element = "struct A{ int v; A()=default; constexpr A(int i):v(i){} A(const A&)=delete; };";
    starts(&format!("{element} A r[4];"), &[], 0);
}

/// Too low with GCC: g++ 13 and 14 run `g`. clang++ 19 ignores the attribute
/// after the definition, with a warning, and so does the front end.
#[test]
fn known_limit_a_function_marked_only_after_its_definition() {
    for attribute in ["constructor", "destructor"] {
        starts(&format!("void g(){{}} __attribute__(({attribute})) void g();"), &[], 0);
        starts(&format!("__attribute__(({attribute})) void g(); void g(){{}}"), &[], 1);
    }
}

/// g++ 13, g++ 14, clang++ 19 and clang++ 22 define nothing here, since no body that names
/// `X<int>::m` is instantiated, and it does not start. A known limit until WP-802 (too high):
/// Kiln WP-5674 no longer marks a variable that only an uninstantiated body names.
#[test]
fn a_member_named_only_in_a_template_that_nothing_instantiates_does_not_start() {
    for user in [
        "template<class T> int u(){ return X<int>::m; }",
        "template<class T> struct C{ int u(){ return X<int>::m; } }; C<int> c;",
        "template<class T> int u(){ if constexpr(sizeof(T)==1) return X<int>::m; return 0; } \
         int w(){ return u<int>(); }",
        "template<class T> int u(){ return X<T>::m; }",
    ] {
        for value in ["f()", "3"] {
            starts(&format!("{X}{value}; {user}"), &[], 0);
        }
    }
    // The control: the body is instantiated.
    let user = "template<class T> int u(){ return X<int>::m; } int w(){ return u<int>(); }";
    for (value, by) in [("f()", By::Runs), ("3", By::Undeclared)] {
        let text = format!("{X}{value}; {user}");
        starts(&text, &["X<int>::m"], 0);
        for standard in STANDARDS {
            let read = read_with(&text, standard, true).unwrap();
            assert_eq!(read.starts[0].by, by, "{standard}\n{text}");
        }
    }
}

/// The start-up list is one too short with GCC (g++ 13 / 14 run the initializer, clang++ 19 / 22
/// do not). Until WP-802 it was one too long with clang: since Kiln WP-5674 a variable is
/// instantiated where its use counts, as clang does it, and a default argument that no call
/// takes is no such use.
#[test]
fn known_limit_a_variable_that_a_default_argument_names_itself() {
    /// Whether the compiler runs the initializer of `X<int>::m`: measured at C++17, 20 and 23.
    const RUN_BY: [(&str, bool); 4] =
        [("g++-13", true), ("g++-14", true), ("clang++-19", false), ("clang++-22", false)];
    let listed = false;
    for function in ["void h(int* a=&X<int>::m);", "void h(int a=X<int>::m);"] {
        default_argument(function, listed);
        // A call takes it: all four compilers run it.
        default_argument(&format!("{function} void k(){{ h(); }}"), true);
    }
    let too_short: Vec<_> = RUN_BY.iter().filter(|(_, runs)| *runs && !listed).collect();
    assert_eq!(too_short, [&("g++-13", true), &("g++-14", true)]);
}

/// The controls. No compiler starts `X<int>::m` for the first four: a
/// conversion, and an argument in a template. All three do if a call takes it.
#[test]
fn a_default_argument_counts_where_every_compiler_instantiates_it() {
    for function in [
        "void h(G a=1);",
        "void h(G a={1});",
        "template<class T> void h(int a=g<int>());",
        "template<class T> struct S{ void h(int a=g<int>()); }; S<int>* s;",
    ] {
        default_argument(function, false);
    }
    default_argument("void h(int a=g<int>()); void k(){ h(); }", true);
    default_argument("void h(G a=G(1)); void k(){ h(); }", true);
}

/// The price: the same without a compiler that runs it. A `constexpr` or a
/// `constinit` on any declaration ends it.
#[test]
fn an_ordinary_constant_that_nothing_demands_starts() {
    for one in [
        "int x=5;",
        "const int x=5;",
        "static const int x=5;",
        "namespace n{ namespace{ int x=5; } }",
        "thread_local int x=5;",
        "inline int x=5;",
        "const char* x=\"text\";",
        "const char x[]=\"text\";",
        "int* x=nullptr;",
        "extern int o; int& x=o;",
        "enum E{ a }; E x=a;",
        "struct P{ int i; }; P x={1};",
        "struct P{ int i=1; }; P x;",
        "struct P{ constexpr P(){} }; P x;",
        "template<class T> int v=f(); template<> int v<int> =3;",
        // g++ keeps these two constant: the array is inside one object.
        &format!("{ASKED}struct A{{ S a[2]; }}; extern const A x={{{{\"a\",\"b\"}}}};"),
        &format!("{ASKED}struct H{{ R r[2]; int i; }}; H x={{{{{{\"a\",1}},{{\"b\",2}}}},3}};"),
    ] {
        beside(&STANDARDS, one, 1);
    }
    for none in [
        "constexpr int x=5;",
        "inline constexpr int x=5;",
        // The keyword is on any one of the declarations.
        "extern const int x; constexpr int x=5;",
        "extern const int x; extern const int x; constexpr int x=5;",
        "struct P{ int i=1; }; constexpr P x;",
    ] {
        beside(&STANDARDS, none, 0);
    }
    for none in ["constinit int x=5;", "extern constinit int x; int x=5;"] {
        beside(&FROM_20, none, 0);
    }
    // Zeroed: nothing to give.
    for none in ["int x;", "static int x[3];", "struct P{ int i; }; P x;", "extern int x;"] {
        beside(&STANDARDS, none, 0);
    }
}

/// `std::array<S, 2>` as the library has it: g++ keeps it constant.
#[test]
fn an_array_inside_one_object_of_the_library_starts() {
    let array = "namespace std{ template<class T, int N> struct array{ T e[N]; }; } ";
    beside(&STANDARDS, &format!("{ASKED}{array}std::array<S,2> x={{{{\"a\",\"b\"}}}};"), 1);
    beside(
        &STANDARDS,
        &format!("{ASKED}{array}constexpr std::array<S,2> x={{{{\"a\",\"b\"}}}};"),
        0,
    );
}

/// A static data member of an ordinary class is no exception. The constant of
/// the class is fixed, as for a class template.
#[test]
fn a_static_member_of_an_ordinary_class_is_asked_too() {
    for (class, count) in [
        ("static int m; }; int O::m=5;", 1),
        ("static const int m; }; const int O::m=5;", 1),
        ("static inline int m=5; };", 1),
        ("static inline const int m=5; };", 1),
        ("struct I{ static int m; }; }; int O::I::m=5;", 1),
        ("static const int m=5; }; const int O::m;", 0),
        ("enum E{ a }; static const E m=a; }; const O::E O::m;", 0),
        ("static constexpr int m=5; }; constexpr int O::m;", 0),
        ("static const int m; }; constexpr int O::m=5;", 0),
        ("static int m; }; int O::m;", 0),
        // Declared only.
        ("static const int m=5; };", 0),
    ] {
        beside(&STANDARDS, &format!("struct O{{ {class}"), count);
    }
    beside(&FROM_20, "struct O{ static constinit int m; }; int O::m=5;", 0);
    beside(
        &STANDARDS,
        &format!("{ASKED}struct O{{ static const R m[]; }}; const R O::m[]={{{{\"a\",1}}}};"),
        1,
    );
}

/// An ordinary constant is named by itself, and can be accepted by its name.
/// It has run nothing, so one that comes with the move is no change.
#[test]
fn an_ordinary_constant_has_a_name_and_has_run_nothing() {
    let text = "int f(); namespace legacy{ struct E; int a=5; int b=f(); \
         struct O{ static int m; }; int O::m=5; }";
    for standard in STANDARDS {
        let pre = read_with(text, standard, true).unwrap();
        let post = read_with(&text.replace("legacy", "acme"), standard, true).unwrap();
        let found = constants(&pre, &post);
        assert_eq!(found.values().collect::<Vec<_>>().len(), 2, "one key in both images");
        let names: BTreeSet<&str> = found.values().map(String::as_str).collect();
        assert_eq!(names, ["legacy::O::m", "legacy::a"].into());
        let all = found.into_keys().collect();
        assert_eq!([&pre, &post].map(|s| without(s, &all).starts.len()), [1, 1]);
    }
    compare(text, None, None);
    compare("int f(); int b=f();", Some("int f(); int b=f(); int a=5;"), None);
    let x = format!("{X}f(); int u(){{ return X<int>::m; }} ");
    compare(&x, Some(&format!("{x}int a=5;")), Some(&Why::OrderSensitive));
}

/// A `const` member of integral or enumeration type that is initialized in the
/// class has to be a constant, unless it is inline. The standard library is
/// full of them.
#[test]
fn an_instantiated_constant_of_the_class_does_not_start() {
    let member = |types: &str, ty: &str, init: &str| {
        format!(
            "{types} template<class T> struct X{{ static {ty} m={init}; }}; \
             template<class T> {ty} X<T>::m; const void* u(){{ return &X<int>::m; }}"
        )
    };
    for (types, ty) in [
        ("", "const int"),
        ("", "const bool"),
        ("using I=const unsigned long;", "I"),
        ("enum E{ a };", "const E"),
        ("enum class E{ a };", "const E"),
    ] {
        let init = if types.contains('E') { "E::a" } else { "sizeof(T)" };
        starts(&member(types, ty, init), &[], 0);
    }
    // A compiler can accept another type there, as an extension. The standard
    // demands nothing of it.
    for standard in STANDARDS {
        let given = [&*format!("-std={standard}"), "-Wno-static-float-init"];
        let (outcome, read) = parse_with(&member("", "const double", "3.0"), "m.cpp", &given, true);
        assert_eq!(outcome.status, Status::Ok, "{}", outcome.message);
        assert_eq!(read.unwrap().unwrap().instantiated().collect::<Vec<_>>(), ["X<int>::m"]);
    }
    // Inline, so it may be dynamic. The definition outside has no initializer.
    for init in ["3", "sizeof(T)"] {
        starts(
            &format!(
                "template<class T> struct X{{ static inline const int m={init}; }}; \
                 const int* u(){{ return &X<int>::m; }}"
            ),
            &["X<int>::m"],
            0,
        );
    }
    starts(
        "int f(); template<class T> struct X{ static inline const int m=f(); }; \
         const int* u(){ return &X<int>::m; }",
        &["X<int>::m"],
        0,
    );
}

/// As [`starts`], for programs that need C++20.
#[track_caller]
fn starts_from_20(text: &str, instantiated: &[&str], ordinary: u64) {
    for standard in ["c++20", "c++23"] {
        let read = read_with(text, standard, true).unwrap();
        assert_eq!(read.instantiated().collect::<Vec<_>>(), instantiated, "{standard}\n{text}");
        assert_eq!(read.ordinary(), ordinary, "{standard}\n{text}");
    }
}

#[test]
fn an_instantiated_variable_declared_constinit_does_not_start() {
    for text in [
        // On the declaration in the class only: a definition outside has not
        // to repeat it.
        "template<class T> struct X{ static constinit int m; }; template<class T> int X<T>::m=3; \
         int u(){ return X<int>::m; }",
        "template<class T> struct X{ static inline constinit int m=3; }; int u(){ return X<int>::m; }",
        "template<class T> struct O{ struct I{ static constinit int m; }; }; \
         template<class T> int O<T>::I::m=3; int u(){ return O<int>::I::m; }",
        "template<class T> constinit int v=3; int u(){ return v<int>; }",
        "template<class T> int v=3; template<class T> constinit int v<T*> =3; \
         int u(){ return v<int*>; }",
    ] {
        starts_from_20(text, &[], 0);
    }
}

/// g++ 13 and 14 make and start a variable marked GNU `used` as soon as its
/// class is instantiated: a class registers itself so. clang++ 19 does not, and
/// with clang the count is too high.
#[test]
fn a_member_marked_used_starts_with_its_class() {
    for (member, outside) in [
        ("[[gnu::used]] static inline int r=f();", ""),
        ("[[gnu::used]] static int r;", "template<class T> int Reg<T>::r=f();"),
        ("static int r;", "template<class T> [[gnu::used]] int Reg<T>::r=f();"),
        ("__attribute__((used)) static inline int r=f();", ""),
    ] {
        let reg = format!("int f(); template<class T> struct Reg{{ {member} }}; {outside}");
        let text = format!("{reg} struct Y: Reg<Y>{{}};");
        starts(&text, &["Reg<Y>::r"], 0);
        for standard in STANDARDS {
            let read = read_with(&text, standard, true).unwrap();
            assert_eq!((read.starts[0].init, read.starts[0].by), (Init::Runs, By::Runs), "{text}");
        }
        // Nothing instantiates the class, or another unit does.
        for none in [
            "Reg<int>* p;",
            "template<class T> struct Z: Reg<T>{};",
            "extern template struct Reg<int>;",
        ] {
            starts(&format!("{reg} {none}"), &[], 0);
        }
    }
}

/// All three compilers start `v<int>` where it is used, and none where only its
/// type is asked.
#[test]
fn a_variable_template_marked_used_starts_where_it_is_instantiated() {
    let v = "int f(); template<class T> [[gnu::used]] int v=f();";
    starts(&format!("{v} int u(){{ return v<int>; }}"), &["v<int>"], 0);
    starts(&format!("{v} template int v<int>;"), &["v<int>"], 0);
    starts(v, &[], 0);
    starts(&format!("{v} using A=decltype(v<int>);"), &[], 0);
}

/// A `constexpr` runs nothing with g++ 13, g++ 14 or clang++ 19, marked `used` or
/// not. With `constinit`, g++ 13 and 14 register the destructor.
#[test]
fn a_member_marked_used_and_constexpr_does_not_start() {
    let reg = |member: &str| {
        format!(
            "struct D{{ constexpr D(){{}} ~D(); }}; template<class T> struct Reg{{ \
             [[gnu::used]] static {member} }}; struct Y: Reg<Y>{{}};"
        )
    };
    starts(&reg("constexpr int r=5;"), &[], 0);
    starts_from_20(&reg("constinit inline D r;"), &["Reg<Y>::r"], 0);
}

/// Too high: g++ 13, g++ 14 and clang++ 19 run nothing for these. The class is
/// instantiated, the member is marked `used`, and the front end has not made its
/// definition, so nothing says that its value is a constant.
#[test]
fn known_limit_a_constant_member_marked_used() {
    let reg = |member: &str| {
        format!(
            "template<class T> struct Reg{{ [[gnu::used]] static {member} }}; \
             struct Y: Reg<Y>{{}};"
        )
    };
    starts(&reg("inline int r=5;"), &["Reg<Y>::r"], 0);
    starts(&reg("int r;"), &["Reg<Y>::r"], 0);
    starts_from_20(&reg("constinit inline int r=5;"), &["Reg<Y>::r"], 0);
}

/// Kiln does not carry `constinit` from the class to the instantiated
/// definition of a member that is a template itself. So it starts, and its
/// unit can be refused without need.
#[test]
fn constinit_on_a_static_member_template_is_not_seen() {
    starts_from_20(
        "template<class T> struct O{ template<class U> static constinit int m; }; \
         template<class T> template<class U> int O<T>::m=3; int u(){ return O<int>::m<int>; }",
        &["O<int>::m<int>"],
        0,
    );
    starts_from_20(
        "struct O{ template<class U> static constinit int m; }; \
         template<class U> int O::m=3; int u(){ return O::m<int>; }",
        &["O::m<int>"],
        0,
    );
}

/// No initializer and nothing to construct: the variable is only zeroed.
#[test]
fn an_instantiated_variable_that_is_only_zeroed_does_not_start() {
    let member = |types: &str, ty: &str| {
        format!(
            "{types} template<class T> struct X{{ static {ty} m; }}; \
             template<class T> {ty} X<T>::m; void* u(){{ return (void*)&X<int>::m; }}"
        )
    };
    starts(&member("", "int"), &[], 0);
    for class in ["struct P{ int a; };", "struct P{ int a; P()=default; };", "struct P{};"] {
        starts(&member(class, "P"), &[], 0);
        starts(&member(&format!("{class} using A=P[2];"), "A"), &[], 0);
    }
    // The twins: a constructor runs, even if it does nothing, or something
    // runs at exit.
    for types in [
        "struct P{ int a; P(){} };",
        "struct P{ int a=1; };",
        "struct P{ int a=1; P()=default; };",
        "struct Q{ Q(); }; struct P{ Q q; };",
        "struct P{ ~P(); };",
        "struct P{ virtual int f(); };",
    ] {
        starts(&member(types, "P"), &["X<int>::m"], 0);
        let array = member(&format!("{types} using A=P[2];"), "A");
        starts(&array, &["X<int>::m"], 0);
    }
    // Asked for, and defined elsewhere if at all.
    starts(
        "struct P{ int a; }; template<class T> struct X{ static P m; }; \
         P* u(){ return &X<int>::m; }",
        &["X<int>::m"],
        0,
    );
}

/// The initializer of a variable that is dropped after an error is not the
/// same as none.
#[test]
fn an_initializer_with_an_error_is_no_missing_one() {
    for init in ["no_such_name", "T::none", "\"text\"", "{1,2}"] {
        let text = format!(
            "template<class T> struct X{{ static int m; }}; template<class T> int X<T>::m={init}; \
             int u(){{ return X<int>::m; }}"
        );
        for standard in STANDARDS {
            let (outcome, read) = parse(&text, standard, true);
            assert_ne!(outcome.status, Status::Ok, "{standard}\n{text}");
            if let Some(read) = read {
                let read = read.unwrap();
                assert_eq!(
                    read.instantiated().collect::<Vec<_>>(),
                    ["X<int>::m"],
                    "{standard}\n{text}"
                );
            }
        }
    }
}

/// g++ registers a destructor that Kiln and clang find to be constant.
#[test]
fn a_constant_destruction_is_a_start() {
    const R: &str = "struct R{ int v; constexpr R(int i):v(i){} constexpr ~R(){} }; ";
    starts_from_20(&format!("{R}R a(1); constinit R b(1);"), &[], 2);
    starts_from_20(
        &format!(
            "{R}template<class T> struct X{{ static constinit R m; }}; \
             template<class T> R X<T>::m(1); int u(){{ return X<int>::m.v; }}"
        ),
        &["X<int>::m"],
        0,
    );
}
