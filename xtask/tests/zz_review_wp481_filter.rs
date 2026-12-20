//! Review probe (WP-481): the interim harness filter must never leave out an
//! entry that `spec/cdb.md` §6 calls C or C++. §6: the language is "the last
//! `-x`/`--language` value before the input"; "one that is the value of
//! another option is not a language". An entry left out of the closure
//! database also counts as found, so the run stays closed-world without it.

use std::collections::BTreeSet;
use std::path::Path;

use slip_model::json::{self, Value};
use xtask::corpus::targets::{self, FilteredDatabase};

fn entry(args: &[&str], file: &str) -> Value {
    let text = format!(
        "{{\"directory\":\"/c/build\",\"arguments\":[{}],\"file\":\"{file}\"}}",
        args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(",")
    );
    json::parse(text.as_bytes()).unwrap()
}

#[test]
fn zz_x_after_the_input_is_not_the_language() {
    // clang: "'-x assembler-with-cpp' after last input file has no effect"; a.cpp is C++.
    let e = entry(&["c++", "-c", "/c/src/a.cpp", "-x", "assembler-with-cpp"], "/c/src/a.cpp");
    assert_eq!(targets::unsupported_language_of(&e), None, "a C++ entry must be kept");
}

#[test]
fn zz_x_as_the_value_of_another_option_is_not_the_language() {
    // `-Xclang -x -Xclang c++`: both `-x` and `c++` are values of -Xclang; b.cpp is C++.
    let e = entry(&["c++", "-Xclang", "-x", "-Xclang", "c++", "-c", "/c/src/b.cpp"], "/c/src/b.cpp");
    assert_eq!(targets::unsupported_language_of(&e), None, "a C++ entry must be kept");
}

#[test]
fn zz_closure_filter_drops_a_cxx_unit_and_still_counts_it_found() {
    let db = br#"[
  {"directory":"/c/build","arguments":["c++","-c","/c/src/a.cpp"],"file":"/c/src/a.cpp"},
  {"directory":"/c/build","arguments":["c++","-c","/c/src/b.cpp","-x","assembler-with-cpp"],"file":"/c/src/b.cpp"}
]"#;
    let units: BTreeSet<String> = ["a.cpp", "b.cpp"].into_iter().map(str::to_owned).collect();
    let FilteredDatabase { database, missing, left_out } =
        targets::filter_database_with_report(db, Path::new("/c/src"), &units).unwrap();
    let text = String::from_utf8(database).unwrap();
    // b.cpp is gone from the database slip reads, yet not missing: closed_world stays true.
    assert!(
        text.contains("b.cpp"),
        "C++ unit b.cpp left out ({left_out:?}), missing={missing:?}: the run stays closed-world without one of its readers"
    );
}
