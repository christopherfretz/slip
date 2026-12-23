//! Review probes for WP-622: each test states what an image must show.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Files = &'static [(&'static str, &'static str)];

fn root(tag: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("zz-wp622-{tag}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, files: &[(&str, &str)]) -> Vec<String> {
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    files.iter().map(|f| f.0.to_owned()).filter(|f| f.ends_with(".cpp")).collect()
}

fn slip(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_slip"))
        .args(args)
        .env("SLIP_HARNESS", "1")
        .current_dir(dir)
        .output()
        .unwrap()
}

fn db(dir: &Path, src: &Path, units: &[String]) {
    let rows: Vec<_> = units
        .iter()
        .map(|u| {
            let (d, s) = (dir.display(), src.display());
            format!(
                "{{\"directory\":\"{d}\",\"file\":\"{s}/{u}\",\"arguments\":[\"clang++\",\
                 \"-std=c++20\",\"-I{s}\",\"-c\",\"{s}/{u}\"]}}"
            )
        })
        .collect();
    fs::write(dir.join("cdb.json"), format!("[{}]", rows.join(","))).unwrap();
}

fn verdict(tag: &str, rule: &str, pre: Files, post: Files) -> String {
    let dir = root(tag);
    let (a, b) = (dir.join("pre"), dir.join("post"));
    let units = write(&a, pre);
    write(&b, post);
    fs::write(dir.join("rule.txt"), rule).unwrap();
    db(&dir, &a, &units);
    let out = slip(&dir, &["parse", "--db", "cdb.json", "--store", "store", "-j", "1"]);
    let text = String::from_utf8(out.stdout).unwrap();
    let plan = text.lines().find_map(|l| l.strip_prefix("plan ")).expect("a plan").trim();
    let image = ["--root", a.to_str().unwrap(), "--post", b.to_str().unwrap()];
    let mut args = vec!["declare", "--plan", plan, "--store", "store", "--from", "rule.txt"];
    args.extend(["--out", "d.decl", "--owned", image[1]]);
    args.extend(image);
    let out = slip(&dir, &args);
    assert!(out.status.success(), "{out:?}");
    let mut args = vec!["verify", "--plan", plan, "--store", "store", "--round", "1"];
    args.extend(["--declared", "d.decl", "-j", "1"]);
    args.extend(image);
    let text = String::from_utf8(slip(&dir, &args).stdout).unwrap();
    text.lines().last().unwrap_or_default().to_owned()
}

/// What GCC 14's program of `src` returns.
fn gcc(dir: &Path, src: &Path, units: &[String]) -> Option<i32> {
    let prog = dir.join("prog");
    let mut cmd = Command::new("g++-14");
    cmd.args(["-std=c++20", "-w", "-O2", "-I."]).args(units).arg("-o").arg(&prog);
    let ok = cmd.current_dir(src).status().expect("g++-14").success();
    ok.then(|| Command::new(&prog).status().unwrap().code().unwrap())
}

/// Migrates `files`; GCC's value before and, when something is published, after.
fn migrate(tag: &str, files: Files, ladders: bool) -> (Option<i32>, Option<Option<i32>>) {
    let dir = root(&format!("{tag}-{ladders}"));
    let src = dir.join("src");
    let units = write(&src, files);
    db(&dir, &src, &units);
    let owned = src.to_str().unwrap();
    let mut args = vec!["migrate", "run", "--closed-world", "--db", "cdb.json"];
    args.extend(["--from", "legacy", "--to", "acme", "-j", "2", "--owned", owned]);
    let dep = src.join("dep");
    if dep.exists() {
        args.extend(["--readonly", dep.to_str().unwrap()]);
    }
    args.extend(["--store", "st", "--patch", "out.patch"]);
    if ladders {
        args.push("--site-ladders");
    }
    let out = slip(&dir, &args);
    eprintln!("{}", String::from_utf8_lossy(&out.stdout));
    let before = gcc(&dir, &src, &units);
    let patch = fs::read_to_string(dir.join("out.patch")).unwrap_or_default();
    if patch.is_empty() {
        return (before, None);
    }
    eprintln!("{patch}");
    fs::write(dir.join("rel.patch"), patch.replace(&format!("{owned}/"), "")).unwrap();
    let mut apply = Command::new("patch");
    apply.args(["-s", "-p0", "-i", "../rel.patch"]).current_dir(&src);
    assert!(apply.status().unwrap().success());
    (before, Some(gcc(&dir, &src, &units)))
}

const STAYER: &str = "relocate legacy => :: acme\nstayer legacy::w(int)\n";
const PRE: Files = &[(
    "a.cpp",
    "namespace beta { int z(); }\n\
     namespace legacy { extern \"C\" int w(int a) { return a; } }\n\
     namespace legacy { int m() { return legacy::w(1); } }\n\
     int main() { return legacy::m(); }\n",
)];

/// A declared stayer that the image declares in an unrelated namespace.
#[test]
fn zz_stayer_moved_to_an_unrelated_namespace_is_refused() {
    let post: Files = &[(
        "a.cpp",
        "namespace beta { int z(); }\n\
         namespace beta { extern \"C\" int w(int a) { return a; } }\n\
         namespace acme { int m() { return beta::w(1); } }\n\
         int main() { return acme::m(); }\n",
    )];
    assert_eq!(verdict("beta", STAYER, PRE, post), "verdict not verified");
}

/// The same, declared in no namespace.
#[test]
fn zz_stayer_moved_to_the_global_namespace_is_refused() {
    let post: Files = &[(
        "a.cpp",
        "namespace beta { int z(); }\n\
         extern \"C\" int w(int a) { return a; }\n\
         namespace acme { int m() { return ::w(1); } }\n\
         int main() { return acme::m(); }\n",
    )];
    assert_eq!(verdict("global", STAYER, PRE, post), "verdict not verified");
}

/// A friend declaration is one of the namespace around its class.
#[test]
fn zz_a_definition_that_leaves_the_namespace_of_a_friend_is_refused() {
    let pre: Files = &[(
        "a.cpp",
        "namespace beta { int z(); }\n\
         namespace other { extern \"C\" { class K { int n = 1; friend int hv(K *); }; } }\n\
         namespace other { extern \"C\" int hv(other::K *k) { return k->n; } }\n\
         namespace legacy { int moves(); }\n\
         int main() { other::K k; return other::hv(&k); }\n",
    )];
    let post: Files = &[(
        "a.cpp",
        "namespace beta { int z(); }\n\
         namespace other { extern \"C\" { class K { int n = 1; friend int hv(K *); }; } }\n\
         namespace beta { extern \"C\" int hv(other::K *k) { return k->n; } }\n\
         namespace acme { int moves(); }\n\
         int main() { other::K k; return beta::hv(&k); }\n",
    )];
    assert_eq!(
        verdict("friend", "relocate legacy => :: acme\n", pre, post),
        "verdict not verified"
    );
}

const NESTED: Files = &[(
    "a.cpp",
    "namespace legacy::in { extern \"C\" int w(int a) { return a; } }\n\
     namespace legacy { int m() { return legacy::in::w(1); } }\n\
     int main() { return legacy::m(); }\n",
)];

/// The rule names an outer namespace of the declaration.
#[test]
fn zz_a_nested_stayer_that_moved_is_refused() {
    let rule = "relocate legacy => :: acme\nstayer legacy::in::w(int)\n";
    let post: Files = &[(
        "a.cpp",
        "namespace acme::in { extern \"C\" int w(int a) { return a; } }\n\
         namespace acme { int m() { return acme::in::w(1); } }\n\
         int main() { return acme::m(); }\n",
    )];
    assert_eq!(verdict("nested-kept", rule, NESTED, post), "verdict not verified");
}

/// The same, for a mover that was left behind.
#[test]
fn zz_a_nested_mover_left_behind_is_refused() {
    let post: Files = &[(
        "a.cpp",
        "namespace legacy::in { extern \"C\" int w(int a) { return a; } }\n\
         namespace acme { int m() { return legacy::in::w(1); } }\n\
         int main() { return acme::m(); }\n",
    )];
    let rule = "relocate legacy => :: acme\n";
    assert_eq!(verdict("nested-left", rule, NESTED, post), "verdict not verified");
}

const SPLIT_25_35: Files = &[
    (
        "b.cpp",
        r##"#include "def.h"
#include "own.h"
namespace legacy { int o() { return hv(N{10}); } int (*keep())(N) { return &hv; } }
"##,
    ),
    (
        "def.h",
        r##"#pragma once
#include "dep/dep.h"
namespace legacy { extern "C" constexpr int hv(N a) { return a.n; } }
"##,
    ),
    (
        "dep/dep.h",
        r##"#pragma once
namespace legacy { struct N { int n; }; extern "C" constexpr int hv(N); }
#define HV() hv
#define LHV() legacy::hv
"##,
    ),
    (
        "m.cpp",
        r##"#include "def.h"
#include "own.h"
template<class T, int V = legacy::look(T{3})> int pick(int) { return 1; }
template<class T> int pick(...) { return 2; }
int main() { return pick<legacy::N>(0) * 10 + 0 + legacy::o() + legacy::p(); }
"##,
    ),
    (
        "own.h",
        r##"#pragma once
#include "dep/dep.h"
namespace legacy { int o(); template<class T> constexpr int look(T t) { return hv(t); } inline int p() { return 5; } }
"##,
    ),
];

const SPLIT_41_42: Files = &[
    (
        "b.cpp",
        r##"#include "own.h"
namespace legacy { extern "C" constexpr int hv(int a) { return a; } }
template<class T, int V = legacy::look(T{3})> int pick(int) { return 1; }
template<class T> int pick(...) { return 2; }
namespace legacy { int o() { return pick<int>(0); } }
"##,
    ),
    (
        "dep/dep.h",
        r##"#pragma once
namespace legacy { extern "C" constexpr int hv(int); }
namespace legacy { template<class T> constexpr int look(T t) { return hv(t); } }
#define HV() hv
"##,
    ),
    (
        "m.cpp",
        r##"#include "own.h"
namespace legacy { int h() { return int(sizeof(HV()(1))); } }
int main() { return legacy::h() * 10 + legacy::o(); }
"##,
    ),
    (
        "own.h",
        r##"#pragma once
#include "dep/dep.h"
namespace legacy { int o(); }
"##,
    ),
];

const CONTROL_41_42: Files = &[
    (
        "b.cpp",
        r##"#include "own.h"
namespace legacy { extern "C"  int hv(int a) { return a; } }
namespace legacy { int o() { return look(4); } }
"##,
    ),
    (
        "dep/dep.h",
        r##"#pragma once
namespace legacy { extern "C"  int hv(int); }
namespace legacy { template<class T> constexpr int look(T t) { return hv(t); } }
#define HV() hv
"##,
    ),
    (
        "m.cpp",
        r##"#include "own.h"
namespace legacy { int h() { return HV()(1); } }
int main() { return legacy::h() * 10 + legacy::o(); }
"##,
    ),
    (
        "own.h",
        r##"#pragma once
#include "dep/dep.h"
namespace legacy { int o(); }
"##,
    ),
];

const SPLIT_71_72: Files = &[
    (
        "b.cpp",
        r##"#include "own.h"
namespace legacy::in { extern "C" constexpr int hv(int a) { return a; } }
template<class T, int V = legacy::look(T{3})> int pick(int) { return 1; }
template<class T> int pick(...) { return 2; }
namespace legacy { int o() { return pick<int>(0); } }
"##,
    ),
    (
        "dep/dep.h",
        r##"#pragma once
namespace legacy::in { extern "C" constexpr int hv(int); }
namespace legacy { using in::hv; }
namespace legacy { template<class T> constexpr int look(T t) { return hv(t); } }
"##,
    ),
    (
        "m.cpp",
        r##"#include "own.h"
#define LV() legacy::hv
namespace legacy { inline int hv(const char*) { return 3; } }
int main() { return (LV()("a") + int(sizeof(LV()(1)))) * 10 + legacy::o(); }
"##,
    ),
    (
        "own.h",
        r##"#pragma once
#include "dep/dep.h"
namespace legacy { int o(); }
"##,
    ),
];

const CONTROL_71_72: Files = &[
    (
        "b.cpp",
        r##"#include "own.h"
namespace legacy::in { extern "C"  int hv(int a) { return a; } }
namespace legacy { int o() { return look(4); } }
"##,
    ),
    (
        "dep/dep.h",
        r##"#pragma once
namespace legacy::in { extern "C"  int hv(int); }
namespace legacy { using in::hv; }
namespace legacy { template<class T> constexpr int look(T t) { return in::hv(t); } }
"##,
    ),
    (
        "m.cpp",
        r##"#include "own.h"
#define LV() legacy::hv
namespace legacy { inline int hv(const char*) { return 3; } }
int main() { return (LV()("a") + int(sizeof(LV()(1)))) * 10 + legacy::o(); }
"##,
    ),
    (
        "own.h",
        r##"#pragma once
#include "dep/dep.h"
namespace legacy { int o(); }
"##,
    ),
];

const CLOSURES: Files = &[(
    "m.cpp",
    r##"namespace legacy { extern "C" int hv(int a = [] { return 5; }()); int g() { return hv(); } }
namespace other { extern "C" int hv(int a = [] { return 7; }()); int h() { return hv(); } }
namespace legacy { extern "C" int hv(int a) { return a; } }
int main() { return legacy::g()*10+other::h(); }
"##,
)];

const FOUND: Files = &[
    (
        "dep/d.h",
        r##"extern "C" constexpr int c(int);
namespace acme { extern "C" constexpr int c(int); }
"##,
    ),
    (
        "m.cpp",
        r##"#include "dep/d.h"
extern "C" constexpr int c(int v) { return v; }
namespace legacy {
template <class T, int V = c(T{7})> int p(int) { return 1; }
template <class T> int p(...) { return 2; }
int g() { return p<int>(0); }
}
int main() { return legacy::g(); }
"##,
    ),
];

fn right(tag: &str, files: Files, value: i32) {
    for ladders in [false, true] {
        let (before, after) = migrate(tag, files, ladders);
        assert_eq!(before, Some(value), "{tag}");
        if let Some(after) = after {
            assert_eq!(after, Some(value), "{tag}, ladders {ladders}");
        }
    }
}

/// Programs whose definition or declaration a header shares.
#[test]
fn zz_named_programs_are_not_published_wrong() {
    right("25-35", SPLIT_25_35, 25);
    right("41-42", SPLIT_41_42, 41);
    right("41-42-control", CONTROL_41_42, 14);
    right("71-72", SPLIT_71_72, 71);
    right("71-72-control", CONTROL_71_72, 74);
}

/// Right on main with ladders: two namespaces, two closure defaults.
#[test]
fn zz_two_namespaces_with_closure_defaults_are_published() {
    assert_eq!(migrate("closures", CLOSURES, true), (Some(57), Some(Some(57))));
}

/// WP-675: the use finds another declaration after the move.
#[test]
fn zz_a_use_that_finds_another_declaration() {
    right("found", FOUND, 1);
}
