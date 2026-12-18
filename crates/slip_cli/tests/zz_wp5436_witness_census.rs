//! Review probe (WP-5436 pin move): the `udir_witness` census of `slip migrate survey`
//! (`--from legacy`) on Kiln's two WP-5436 repros, one store per shape. Both are
//! `unknown` gaps at the old pin 3bfc1ab7c and `exact` at 6025a897b.
//! - `anchor`: a header's `lambda-capture` anchor row before the directive
//!   (was `gap.unresolved_name`).
//! - `qualified`: `Out` after the qualified declarator-id `P::print`, found in
//!   `legacy` (was `gap.no_route_evidence`).

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use slip_model::json;

fn census(name: &str, files: &[(&str, &str)], tu: &str) -> Vec<(String, u64)> {
    let root = case_scratch::Scratch::in_test_root_or_temp(&format!("slip-cli-zz5436-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    for (file, text) in files {
        fs::write(root.join(file), text).unwrap();
    }
    let out = oracle::oracle()
        .compile()
        .arg("-std=c++20")
        .arg("-fsyntax-only")
        .arg(format!("-I{}", root.display()))
        .arg(root.join(tu))
        .output()
        .expect("run clang++-19");
    assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    let dir_s = root.to_string_lossy().into_owned();
    let abs = format!("{dir_s}/{tu}");
    let db = root.join("compile_commands.json");
    fs::write(
        &db,
        format!(
            "[{{\"directory\": \"{dir_s}\", \"file\": \"{abs}\", \"arguments\": [\"c++\", \"-std=c++20\", \"-I{dir_s}\", \"-c\", \"{abs}\"]}}]\n"
        ),
    )
    .unwrap();
    let store = root.join("store");
    let args: Vec<OsString> = vec![
        "migrate".into(),
        "survey".into(),
        "--db".into(),
        db.into(),
        "--owned".into(),
        root.to_path_buf().into(),
        "--from".into(),
        "legacy".into(),
        "--to".into(),
        "acme".into(),
        "--store".into(),
        store.clone().into(),
        "-j".into(),
        "1".into(),
    ];
    let o = proc::program(PathBuf::from(env!("CARGO_BIN_EXE_slip"))).args(&args).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&o.stderr));
    let c = json::parse(&fs::read(store.join("census.json")).unwrap()).unwrap();
    let got: Vec<(String, u64)> = c
        .get("udir_witness")
        .and_then(json::Value::as_object)
        .expect("a udir_witness object")
        .iter()
        .map(|(k, n)| (k.clone(), n.as_u64().unwrap()))
        .collect();
    eprintln!("ZZ5436 {name}: {got:?}");
    got
}

fn v(pairs: &[(&str, u64)]) -> Vec<(String, u64)> {
    pairs.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()
}

const FN_H: &str = "#pragma once
template <class F> struct fn;
template <class R> struct fn<R()> { int v = 0; };
inline int capture(fn<int()> f) { return [f] { return f.v; }(); }
";
const SUB_H: &str = "namespace legacy { namespace sub { constexpr int k() { return 7; } } }
";
const ANCHOR: &str = "#include \"fn.h\"
#include \"legacy.h\"
using namespace legacy::sub;
static_assert(k() == 7);
";

const LEGACY_H: &str =
    "namespace legacy { struct Out { int n; }; struct P { int print(Out &o) const; }; }
";
const QUALIFIED: &str = "#include \"legacy.h\"
using namespace legacy;
int P::print(Out &o) const { return o.n; }
";

#[test]
fn zz_wp5436_anchor_row_in_header_is_exact() {
    assert_eq!(
        census("anchor", &[("fn.h", FN_H), ("legacy.h", SUB_H), ("use.cpp", ANCHOR)], "use.cpp"),
        v(&[("exact", 1)])
    );
}

#[test]
fn zz_wp5436_name_after_qualified_declarator_is_exact() {
    assert_eq!(
        census("qualified", &[("legacy.h", LEGACY_H), ("use.cpp", QUALIFIED)], "use.cpp"),
        v(&[("exact", 1)])
    );
}
