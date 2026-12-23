//! Start-up actions of one unit (`spec/landed/exec/WP-651.md` §2) that
//! clang++ 19, clang++ 22 and g++ 14 run, or do not run, against
//! `slip_digest::start_up`.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use slip_digest::map::with_input;
use slip_digest::start_up::{StartUp, start_up};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::migrate::MigrateRule;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn read(text: &str, standard: &str, option: &str) -> StartUp {
    let dir = case_scratch::Scratch::in_test_root_or_temp("slip-digest-start-up-actions")
        .unwrap()
        .canonicalized()
        .unwrap();
    std::fs::write(dir.join("m.cpp"), text).unwrap();
    let argv = ["clang++", &format!("-std={standard}"), "-w", option, "-c", "m.cpp"];
    let observer = Observer {
        id: Digest([6; 32]),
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
    options.start_up = true;
    let rule = MigrateRule::parse("legacy", "acme").unwrap().to_key_rule();
    let rules = RuleTable::new(vec![rule]).unwrap();
    let (shard, read) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        with_input(unit, &<[u8]>::to_vec, |input| start_up(input, &rules)).unwrap()
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{}\n{text}", shard.outcome.message);
    read.unwrap().unwrap()
}

/// The instantiated variables of `text` that start, and how many others.
#[track_caller]
fn starts(text: &str, instantiated: &[&str], ordinary: u64) {
    starts_with("-O0", text, instantiated, ordinary);
}

#[track_caller]
fn starts_with(option: &str, text: &str, instantiated: &[&str], ordinary: u64) {
    for standard in ["c++17", "c++20", "c++23"] {
        let read = read(text, standard, option);
        assert_eq!(read.instantiated().collect::<Vec<_>>(), instantiated, "{standard}\n{text}");
        assert_eq!(read.ordinary(), ordinary, "{standard}\n{text}");
    }
}

/// An `extern` declaration in a function is no definition, and the one that
/// follows outside the function still starts.
#[test]
fn a_definition_after_an_extern_declaration_in_a_function_starts() {
    starts("int f(); int g(){ extern int a; return a; } int a=f();", &[], 1);
    starts(
        "int f(); template<class T> struct X{ static int m; }; template<class T> int X<T>::m=f(); \
         int g(){ extern int a; return a; } int a=f(); int u(){ return X<int>::m; }",
        &["X<int>::m"],
        1,
    );
    // The twin: declared in the function after the definition.
    starts("int f(); int a=f(); int g(){ extern int a; return a; }", &[], 1);
}

/// An explicit instantiation declaration leaves the definition to another
/// unit, also when the initializer has to be instantiated here.
#[test]
fn a_constant_member_that_another_unit_defines_does_not_start_here() {
    let unit = |ty: &str| {
        format!(
            "int f(); int& r(); template<class T> struct X{{ static {ty} m; }}; \
             template<class T> {ty} X<T>::m={}; extern template struct X<int>; \
             int u(){{ return X<int>::m; }}",
            if ty.ends_with('&') { "r()" } else { "f()" }
        )
    };
    starts(&unit("int"), &[], 0);
    starts(&unit("const int"), &[], 0);
    starts(&unit("int&"), &[], 0);
}

/// A compiler may give the value early and need not ([basic.start.static]/3).
#[test]
fn an_early_value_that_is_no_constant_expression_starts() {
    starts("int* a=reinterpret_cast<int*>(0x1000);", &[], 1);
}

/// The evaluation of the initializer reached a limit, so nothing is known.
#[test]
fn an_initializer_that_was_not_decided_starts() {
    let text =
        "constexpr int l(int n){ int s=0; for(int i=0;i<n;++i) s+=i&1; return s; } int a=l(1000);";
    starts_with("-fconstexpr-steps=100", text, &[], 1);
    starts(text, &[], 0);
}

/// The pattern of a partial specialization has no start-up of its own.
#[test]
fn the_member_of_a_partial_specialization_is_a_pattern() {
    starts(
        "int f(); template<class T> struct X; template<class T> struct X<T*>{ static int m; }; \
         template<class T> int X<T*>::m=f(); int u(){ return X<int*>::m; }",
        &["X<int *>::m"],
        0,
    );
}

/// A division by zero is no constant expression ([expr.mul]/4). g++ 14 runs
/// it at start-up, clang gives the value early.
#[test]
#[ignore = "the front end records the folded value as a constant"]
fn a_floating_division_by_zero_is_not_certainly_empty() {
    starts(
        "template<class T> struct X{ static double m; }; template<class T> double X<T>::m=1.0/0.0; \
         double u(){ return X<int>::m; }",
        &["X<int>::m"],
        0,
    );
}
