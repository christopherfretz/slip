//! Review probe (WP-481 r2): the interim harness filter must leave out only
//! entries Slip itself refuses as an unsupported language. Slip plans with
//! `slip_kiln::KilnCheck` (`spec/cdb.md` §6: "Kiln's own command-line parser
//! ... is the authority"); `ByExtension` is the check "used when no front end
//! is linked and in tests". Kiln compiles these entries as C++, so `slip plan`
//! makes each an observer, yet the harness leaves each out, and in a closure
//! run still counts it found.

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
fn zz_x_none_resets_to_the_extension() {
    // clang and Kiln: `-x none` means "by extension"; a.cpp is C++.
    let e = entry(&["c++", "-x", "none", "-c", "/c/src/a.cpp"], "/c/src/a.cpp");
    assert_eq!(targets::unsupported_language_of(&e), None, "a C++ entry must be kept");
}

#[test]
fn zz_header_extensions_kiln_compiles_as_cxx() {
    for ext in ["h", "hh", "hpp", "hxx", "H", "inc", "i"] {
        let file = format!("/c/src/h.{ext}");
        let e = entry(&["c++", "-c", &file], &file);
        assert_eq!(targets::unsupported_language_of(&e), None, ".{ext}: Kiln compiles it as C++");
    }
}

#[test]
fn zz_x_values_kiln_compiles_as_cxx() {
    for x in ["c++-module", "c++-user-header", "c++-system-header", "c++-header-unit-header"] {
        let e = entry(&["c++", "-x", x, "-c", "/c/src/m.cpp"], "/c/src/m.cpp");
        assert_eq!(targets::unsupported_language_of(&e), None, "-x {x}: Kiln compiles it as C++");
    }
}

#[test]
fn zz_closure_filter_drops_a_kiln_cxx_unit_and_still_counts_it_found() {
    let db = br#"[
  {"directory":"/c/build","arguments":["c++","-c","/c/src/a.cpp"],"file":"/c/src/a.cpp"},
  {"directory":"/c/build","arguments":["c++","-x","none","-c","/c/src/b.cpp"],"file":"/c/src/b.cpp"}
]"#;
    let units: BTreeSet<String> = ["a.cpp", "b.cpp"].into_iter().map(str::to_owned).collect();
    let FilteredDatabase { database, missing, left_out } =
        targets::filter_database_with_report(db, Path::new("/c/src"), &units).unwrap();
    let text = String::from_utf8(database).unwrap();
    assert!(
        text.contains("b.cpp"),
        "C++ unit b.cpp left out ({left_out:?}), missing={missing:?}: the run stays closed-world without one of its readers"
    );
}
