//! Review probes for the dropped-nomination outcome rule: lookups that
//! went through the directive in a template the unit never instantiates.
//! Each image keeps the written directive and moves `legacy::go`; the
//! dependent call is left as written, so in the post-image its
//! definition-time ordinary lookup no longer finds the moved function.

use std::fs;

use slip_model::json::{self, Value};
use slip_verify::run::acceptance::Tier;

use super::{Run, case_scratch::Scratch, common, path_str, run};

const DEP: &str = "namespace legacy { int stay(); }\n";
const DEP_LONG: &str = "namespace legacy { int stay(); long go(long x); }\n";
const BEFORE: &str = "namespace legacy { int go(int x) { return x; } }\n";
const AFTER: &str = "namespace acme { int go(int x) { return x; } }\n";
const DIR: &str = "using namespace legacy;\n";

struct Case {
    result: Run,
    json: Value,
}

fn image(tag: &str, dep: &str, pre: &str, post: &str) -> Case {
    let work = Scratch::from_root(common::work_root, &format!("zz-wp492-{tag}"))
        .unwrap()
        .canonicalized()
        .unwrap();
    let inc = "#include \"dep/keep.h\"\n";
    for (side, body) in [("pre", format!("{inc}{BEFORE}{pre}")), ("post", format!("{inc}{AFTER}{post}"))] {
        let root = work.join(side);
        fs::create_dir_all(root.join("dep")).unwrap();
        fs::write(root.join("dep/keep.h"), dep).unwrap();
        fs::write(root.join("a.cpp"), body).unwrap();
    }
    fs::write(work.join("rule"), "relocate legacy => :: acme\n").unwrap();
    let result = run(path_str(&work), &work);
    assert!(result.refused.is_empty() && result.declare_error.is_none(), "{result:?}");
    let json = json::parse(&fs::read(work.join("rep.json")).unwrap()).unwrap();
    Case { result, json }
}

fn tier_count(c: &Case) -> usize {
    c.json.get("verified_by_outcome").and_then(Value::as_array).map_or(0, |a| a.len())
}

fn refused(tag: &str, dep: &str, code: &str) {
    let src = format!("{DIR}{code}");
    let c = image(tag, dep, &src, &src);
    eprintln!("{tag}: tier={:?} states={:?} findings={:?}", c.result.tier, c.result.states, c.result.findings);
    assert_eq!(tier_count(&c), 0, "{tag}: accepted by outcome: {:?}", c.result);
    assert_eq!(c.result.tier.0, 0, "{tag}: {:?}", c.result);
}

#[test]
fn zz_wp492_uninstantiated_dependent_call_left_unqualified_refuses() {
    refused("uninst-dep", DEP, "template<class T> int run(T x){return go(x);}\n");
}

#[test]
fn zz_wp492_uninstantiated_dependent_call_to_a_staying_overload_refuses() {
    refused("uninst-long", DEP_LONG, "template<class T> long run(T x){return go(x);}\n");
}

#[test]
fn zz_wp492_uninstantiated_alias_template_refuses() {
    refused("uninst-alias", DEP, "template<class T> using R = decltype(go(T{}));\n");
}

#[test]
fn zz_wp492_uninstantiated_concept_refuses() {
    refused("uninst-concept", DEP, "template<class T> concept C = requires(T t){ go(t); };\n");
}

#[test]
fn zz_wp492_uninstantiated_default_template_argument_refuses() {
    refused("uninst-default", DEP, "template<class T, int N = sizeof(go(T{}))> struct Q {};\n");
}

/// Control: a non-dependent use in an uninstantiated template, requalified,
/// is accepted by outcome with the directive listed.
#[test]
fn zz_wp492_uninstantiated_template_requalified_control_accepts() {
    let pre = format!("{DIR}template<class T> int run(T x){{return go(1)+x;}}\n");
    let post = pre.replace("go(1)", "::acme::go(1)");
    let c = image("uninst-control", DEP, &pre, &post);
    eprintln!("control: tier={:?} states={:?} findings={:?}", c.result.tier, c.result.states, c.result.findings);
    assert_eq!(tier_count(&c), 1, "{:?}", c.result);
    let _ = Tier::ByOutcome;
}
