//! Programs whose census differs from what the compilers define and start.

#![allow(dead_code)]
#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

use slip_digest::map::with_input;
use slip_digest::start_up::{StartUp, start_up};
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

/// g++ 13 and 14 define and start `Reg<Y>::r` at the use of `Reg<Y>` as a base.
/// clang++ 19 does not.
#[test]
fn a_used_member_of_an_instantiated_class_starts_with_gcc() {
    starts(
        "bool f(); template<class T> struct Reg{ [[gnu::used]] static inline bool r=f(); };\n\
         struct Y: Reg<Y>{ int a; };",
        &["Reg<Y>::r"],
        0,
    );
}

#[test]
fn a_used_member_with_its_definition_outside_the_class_starts_with_gcc() {
    starts(
        "int f(); template<class T> struct Reg{ __attribute__((used)) static int r; };\n\
         template<class T> int Reg<T>::r=f(); struct Y: Reg<Y>{ int a; };",
        &["Reg<Y>::r"],
        0,
    );
}

/// g++ 13 and 14 define and start `X<int>::m` for the unevaluated operand.
#[test]
fn a_member_named_in_typeid_starts_with_gcc() {
    starts(
        "namespace std{ class type_info; } int f(); template<class T> struct X{ static int m; };\n\
         template<class T> int X<T>::m=f(); const std::type_info& u(){ return typeid(X<int>::m); }",
        &["X<int>::m"],
        0,
    );
}

/// g++ 13, g++ 14 and clang++ 19 define nothing: no body that names `X<int>::m`
/// is instantiated.
#[test]
fn a_member_named_only_in_a_template_that_nothing_instantiates_does_not_start() {
    for (value, ordinary) in [("f()", 1), ("3", 1)] {
        starts(
            &format!(
                "int f(); int a=f(); template<class T> struct X{{ static int m; }};\n\
                 template<class T> int X<T>::m={value}; template<class T> int u(){{ return X<int>::m; }}"
            ),
            &[],
            ordinary,
        );
    }
}

/// g++ 13 and 14 run the function. clang++ 19 ignores the attribute after the
/// definition, with a warning.
#[test]
fn a_function_that_is_a_constructor_only_after_its_definition_starts_with_gcc() {
    starts("void g(){} __attribute__((constructor)) void g();", &[], 1);
}
