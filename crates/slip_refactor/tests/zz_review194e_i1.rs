//! Re-check e of WP-194 FR4 (not for merge): WP-193's WA-I1 shapes on 194's head.
#![allow(dead_code, unused_imports, clippy::all)]
mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_kiln::tree::Tree;
use slip_model::migrate::MigrateRule;

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}
type Obs<'a> = Option<&'a [(&'a str, &'a [&'a str])]>;

/// How a pin loop ended.
#[derive(Debug, PartialEq, Eq)]
enum End {
    /// No refusal: the last round's edit set is accepted.
    Converged,
    /// A refusal with `pin none`.
    PinNone,
    /// A refusal whose pins are all stays already.
    Stuck,
    /// The map failed (a named cause such as `unplanned_refusal`).
    PlanError(String),
    /// The fold refused the run (a named cause such as `to_not_namespace`).
    FoldError(String),
}

struct Loop {
    end: End,
    rounds: usize,
    policy: String,
    /// Each round's rendered refusals.
    refusals: Vec<BTreeSet<String>>,
    last: Option<CaseResult>,
}

/// `list` split at each `, ` outside parentheses and angle brackets: a pin's
/// display can hold a parameter list (`legacy::operator*=(OM &, int)`).
fn split_pins(list: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let b = list.as_bytes();
    let mut i = 0;
    while i < b.len() {
        // An operator's name (`operator<`, `operator->*`) is no bracket.
        if list[i..].starts_with("operator") {
            i += "operator".len();
            while i < b.len() && b"<>=!+-*/%^&|~".contains(&b[i]) {
                i += 1;
            }
            continue;
        }
        match b[i] {
            b'(' | b'<' => depth += 1,
            b')' | b'>' => depth -= 1,
            b',' if depth == 0 && b.get(i + 1) == Some(&b' ') => {
                out.push(list[start..i].to_owned());
                start = i + 2;
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(list[start..].to_owned());
    out
}

/// The names a round's rendered refusals pin, and whether one is `pin none`.
fn pins_of(lines: &BTreeSet<String>) -> (bool, Vec<String>) {
    let mut none = false;
    let mut names = Vec::new();
    for l in lines {
        let Some(idx) = l.find(" pin ") else { continue };
        let tail = &l[idx + 5..];
        if tail == "none" {
            none = true;
            continue;
        }
        names.extend(split_pins(tail));
    }
    (none, names)
}

/// Runs the case to the end of the `--on-refusal pin` loop.
fn pin_loop(
    name: &str,
    r: &MigrateRule,
    base_policy: &str,
    files: &[(&str, &str)],
    obs: Obs<'_>,
) -> Loop {
    let mut policy = base_policy.to_owned();
    let mut stays: BTreeSet<String> = BTreeSet::new();
    let mut refusals = Vec::new();
    for round in 1..=6 {
        let tag = format!("{name}-r{round}");
        let res = match run_inline_case(&tag, r.clone(), &policy, files, &[], "verified", &[], obs)
        {
            Ok(res) => res,
            Err(e) => {
                return Loop {
                    end: End::PlanError(e),
                    rounds: round,
                    policy,
                    refusals,
                    last: None,
                };
            }
        };
        if let Some(e) = &res.fold_error {
            let end = End::FoldError(e.clone());
            return Loop { end, rounds: round, policy, refusals, last: Some(res) };
        }
        refusals.push(res.rendered_refusals.clone());
        let (none, names) = pins_of(&res.rendered_refusals);
        let new: BTreeSet<String> = names.into_iter().filter(|n| !stays.contains(n)).collect();
        let end = if res.rendered_refusals.is_empty() {
            Some(End::Converged)
        } else if none {
            Some(End::PinNone)
        } else if new.is_empty() {
            Some(End::Stuck)
        } else {
            None
        };
        if let Some(end) = end {
            return Loop { end, rounds: round, policy, refusals, last: Some(res) };
        }
        for n in new {
            policy.push_str("stay ");
            policy.push_str(&n);
            policy.push('\n');
            stays.insert(n);
        }
    }
    panic!("{name}: the pin loop did not end in 6 rounds: {refusals:?}");
}

/// Compiles every observer's translation unit of `post` with its flags under
/// `clang++-19 -std=c++20`, making an inline namespace reopened as non-inline
/// an error (it changes lookup). `Err` names the first that fails.
fn compile(tag: &str, post: &BTreeMap<String, Vec<u8>>, obs: Obs<'_>) -> Result<(), String> {
    compile_with(tag, post, obs, &["-Werror=inline-namespace-reopened-noninline"])
}

/// [`compile`] with `extra` flags in place of its `-Werror`: for an image whose
/// pre-image already reopens an inline namespace as non-inline (SF-C1).
fn compile_with(
    tag: &str,
    post: &BTreeMap<String, Vec<u8>>,
    obs: Obs<'_>,
    extra: &[&str],
) -> Result<(), String> {
    let pairs: Vec<(&str, &[u8])> = post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), &format!("{tag}-cxx"), &pairs).unwrap();
    let root = tree.root();
    let tus: Vec<(String, Vec<String>)> = match obs {
        Some(o) => o
            .iter()
            .map(|(t, f)| ((*t).to_owned(), f.iter().map(|s| (*s).to_owned()).collect()))
            .collect(),
        None => post
            .keys()
            .filter(|k| {
                std::path::Path::new(k.as_str()).extension().is_some_and(|e| e == "cpp")
                    && !k.starts_with("dep/")
            })
            .map(|k| (k.clone(), Vec::new()))
            .collect(),
    };
    for (tu, flags) in tus {
        let out = std::process::Command::new("clang++-19")
            .args(["-std=c++20", "-fsyntax-only"])
            .args(extra)
            .arg(format!("-I{}", root.display()))
            .args(&flags)
            .arg(root.join(&tu))
            .output()
            .map_err(|e| format!("{tag}: clang++-19: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "{tag}: clang++-19 rejected {tu} {flags:?}:\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
    }
    Ok(())
}

/// Asserts the loop converged and its final image compiles.
fn assert_converged(name: &str, lp: &Loop, obs: Obs<'_>) {
    assert_eq!(
        lp.end,
        End::Converged,
        "{name}: {:?} after {} round(s): {:?}",
        lp.end,
        lp.rounds,
        lp.refusals
    );
    let last = lp.last.as_ref().unwrap();
    compile(name, &last.actual_post, obs).unwrap();
}

fn post(lp: &Loop, file: &str) -> String {
    String::from_utf8(lp.last.as_ref().unwrap().actual_post[file].clone()).unwrap()
}

// ---------------------------------------------------------------------------
// WB3: `nested_opening` pins the block's movers, or keeps when none are local.

fn rr(from: &str, to: &str) -> MigrateRule {
    MigrateRule::parse(from, to).unwrap()
}

/// Runs the loop; prints end, rounds, refusals, the post-image and clang on the
/// pre-image and the final image (no -Werror: a warning is not a rejection).
fn show(name: &str, r: &MigrateRule, policy: &str, files: &[(&str, &str)], obs: Obs<'_>) -> (Loop, Result<(), String>, Result<(), String>) {
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let pre_c = compile_with(&format!("{name}-pre"), &pre, obs, &[]);
    let lp = pin_loop(name, r, policy, files, obs);
    let image: BTreeMap<String, Vec<u8>> = match (&lp.end, &lp.last) {
        (End::Converged, Some(last)) => last.actual_post.clone(),
        _ => pre.clone(),
    };
    let post_c = compile_with(&format!("{name}-post"), &image, obs, &[]);
    let posts: Vec<String> = image
        .iter()
        .filter(|(k, _)| !k.starts_with("dep/"))
        .map(|(k, v)| format!("--- {k}:\n{}", String::from_utf8_lossy(v)))
        .collect();
    eprintln!(
        "PROBE {name}: end={:?} rounds={} policy={:?}\n  refusals={:?}\n  clang pre={:?}\n  clang final={:?}\n{}",
        lp.end, lp.rounds, lp.policy, lp.refusals, pre_c, post_c, posts.join("")
    );
    (lp, pre_c, post_c)
}

// Q1/H1: a later declaration misread `Inline` (macro `inline` empty), where the

const I1_DEP: &str = "#pragma once\nnamespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }\n";
const I1D_B: &str = "X a::\n#define X namespace a::inline\nlegacy { constexpr int g(int) { return 2; } }\n";
const I1D_A: &str = "#include \"dep/o.h\"\n#define X namespace z::\n#include \"b.h\"\n#include \"b.h\"\nnamespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n";
const I1F_A: &str = "#include \"dep/o.h\"\nnamespace other { struct a { struct legacy {}; struct acme {}; };\n#define X struct S :\n#include \"b.h\"\n; }\n#include \"b.h\"\nnamespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n";

#[test]
fn zz_e_i1d_two_inclusions_one_file() {
    show("e-i1d", &rr("a::a::legacy", "a::a::acme"), "", &[("dep/o.h", I1_DEP), ("b.h", I1D_B), ("a.cpp", I1D_A)], None);
}
#[test]
fn zz_e_i1f_two_inclusions_first_is_a_class() {
    show("e-i1f", &rr("a::a::legacy", "a::a::acme"), "", &[("dep/o.h", I1_DEP), ("b.h", I1D_B), ("a.cpp", I1F_A)], None);
}
#[test]
fn zz_e_i1g_two_inclusions_first_is_a_class_stay() {
    let a = "namespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }\nnamespace other { struct a { struct legacy {}; struct acme {}; };\n#define X struct S :\n#include \"b.h\"\n; }\n#include \"b.h\"\nnamespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n";
    show("e-i1g", &rr("a::a::legacy", "a::a::acme"), "stay a::f()\n", &[("b.h", I1D_B), ("a.cpp", a)], None);
}
#[test]
fn zz_e_i1h_two_inclusions_token_two_meanings() {
    let b = "X\n#define X namespace\nlegacy { constexpr int g() { return 2; } }\n";
    let a = "namespace other { struct legacy {}; struct acme {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n";
    show("e-i1h", &rule(), "", &[("b.h", b), ("a.cpp", a)], None);
}
