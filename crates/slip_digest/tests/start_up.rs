//! What a unit starts, and what its start-up leaves unproven
//! (`spec/landed/migrate/WP-631.md`): Kiln's facts of real parses, read by
//! `slip_digest::start_up`.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use slip_digest::map::with_input;
use slip_digest::start_up::{StartUp, Why, start_up, why};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

/// Parses `text` and reads its start-up, at one standard.
fn read_with(text: &str, standard: &str, facts: bool) -> Result<StartUp, String> {
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-digest-start-up")
        .unwrap()
        .canonicalized()
        .unwrap();
    std::fs::write(dir.join("m.cpp"), text).unwrap();
    let argv = ["clang++", &format!("-std={standard}"), "-c", "m.cpp"];
    let observer = Observer {
        id: Digest([5; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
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
    assert_eq!(shard.outcome.status, Status::Ok, "{}\n{text}", shard.outcome.message);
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
    // Nothing runs for a constant.
    starts(&format!("{X}3; int u(){{ return X<int>::m; }}"), &[], 0);
    starts("int f(); template<class T> int v=f(); int u(){ return v<int>; }", &["v<int>"], 0);
    starts(
        "int f(); template<class T> struct X{ static inline int m=f(); }; int u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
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
            "int f(); constexpr int g(){{ return 1; }} \
             template<class T> struct X{{ static int m; }}; \
             template<class T> int X<T>::m=[]{{ if constexpr(sizeof(T)==sizeof({starting})) \
             return f(); else return 1; }}(); \
             namespace legacy{{ struct E; }} int u(){{ return X<int>::m+X<char>::m; }}"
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
fn zz_early_then_runs() {
    let pre = "int f(); int g; namespace legacy{ struct E; long a=(long)&g; int b=f(); }";
    let post = "int f(); int g; namespace acme{ struct E; long a=f(); int b=f(); }";
    compare(pre, Some(post), Some(&changed(&["acme::a"])));
}

/// Of two variables that the rule makes one, the one of the same key answers.
#[test]
fn zz_match_same_key_first() {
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
fn zz_a_local_is_matched_by_function_and_name() {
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

/// What is only declared does not start; what Kiln could not decide does.
#[test]
fn zz_declared_and_undecided() {
    let user = "namespace legacy{ inline int u(){ return X<int>::m; } } ";
    compare(&format!("{X}f(); extern int e; {user}"), None, None);
    starts(&format!("{X}f(); extern int e; {user}"), &["X<int>::m"], 0);
    let steps = "constexpr int s(int n){ int r=0; for(int i=0;i<n;++i) r+=i&1; return r; } ";
    starts(&format!("{steps}int a=s(30000000);"), &[], 1);
}

/// A constant whose evaluation reaches the step limit is no longer constant.
#[test]
fn zz_undecided_local() {
    let steps = "constexpr int s(int n){ int r=0; for(int i=0;i<n;++i) r+=i&1; return r; } ";
    let pre = format!("{steps}inline int o(){{ static int v=s(3); return v; }}");
    let post = pre.replace("s(3)", "s(30000000)");
    compare(&pre, Some(&post), Some(&changed(&["o()::v"])));
}
