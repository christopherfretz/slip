//! WP-193 fix rounds 2 and 3: the refusals of the block plan and their pin
//! sets (`docs/wp/WP-193.md` "Fix round 2", "Fix round 3",
//! `docs/design/09-namespace-migration.md` §4 S5, §5.3, §11.3).
//!
//! The class under test: a refusal or a user's `stay` that the block plan
//! drops, or that its pin set makes uncurable, so the run either stops
//! needlessly or moves what it was told to keep. Every case runs the
//! `--on-refusal pin` loop (each round's pins join the policy as stays) to its
//! end and, where the run edits, compiles the final image with
//! `clang++-19 -std=c++20` under every observer's flags.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::migrate_driver::{CaseResult, run_inline_case};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::{PinSite, Place, Reason};
use slip_model::hash::content_digest;
use slip_model::migrate::{
    BlockDisposition, BlockRefusal, BlockRefusalKind, FileBasisPart, MigrateRule, Policy,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold};
use slip_refactor::relocate::{BlobSink, MigratePlan, extract_facts, plan_unit, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn multi() -> MigrateRule {
    MigrateRule::parse("legacy", "acme::v2").unwrap()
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
    /// Each round's pins per rendered refusal (`CaseResult::refusal_pins`).
    pins: Vec<BTreeMap<String, Vec<String>>>,
    last: Option<CaseResult>,
}

/// The names a round's refusals pin, and whether one is `pin none`. Read
/// from the driver's lists, not by splitting the rendered line (whose
/// `", "` join a signature also holds).
fn pins_of(lists: &BTreeMap<String, Vec<String>>) -> (bool, Vec<String>) {
    let mut none = false;
    let mut names = Vec::new();
    for pins in lists.values() {
        if pins.is_empty() {
            none = true;
        }
        names.extend(pins.iter().cloned());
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
    let mut pins = Vec::new();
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
                    pins,
                    last: None,
                };
            }
        };
        if let Some(e) = &res.fold_error {
            let end = End::FoldError(e.clone());
            return Loop { end, rounds: round, policy, refusals, pins, last: Some(res) };
        }
        refusals.push(res.rendered_refusals.clone());
        pins.push(res.refusal_pins.clone());
        let (none, names) = pins_of(&res.refusal_pins);
        if none {
            assert_pin_none_uncurable(name, r, &policy, files, obs, &res.rendered_refusals);
        }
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
            return Loop { end, rounds: round, policy, refusals, pins, last: Some(res) };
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

/// The cases of this file whose loop renders `pin none`, each with the reason no
/// stay set cures it (WP-193 FR4, WD4).
const UNCURABLE_HERE: &[(&str, &str, &str)] = &[(
    "open1-units-using-enum",
    "refuse(contested)",
    "the rejected replace has no subject: the block's one declaration in the renaming \
     reading, `using enum`, is no unit, so no `stay` names anything that takes the \
     replace away; the run fails closed and edits nothing (fix round 4, OPEN-3)",
)];

/// WD4's invariant on every round of every case in this file, strict from fix
/// round 4's OPEN-1: a refusal rendered `pin none` is listed with the reason no
/// stay cures it, and staying every unit under `--from` does not cure it
/// (otherwise its pin set should name a cure). No curable exception.
fn assert_pin_none_uncurable(
    name: &str,
    r: &MigrateRule,
    policy: &str,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    lines: &BTreeSet<String>,
) {
    let all = format!("{policy}stay {}::*\n", MigrateRule::format_path(&r.from));
    let tag = format!("{name}-stay-all");
    let res = run_inline_case(&tag, r.clone(), &all, files, &[], "verified", &[], obs);
    let cured =
        res.as_ref().is_ok_and(|res| res.fold_error.is_none() && res.rendered_refusals.is_empty());
    for line in lines.iter().filter(|l| l.ends_with(" pin none")) {
        assert!(
            UNCURABLE_HERE
                .iter()
                .any(|(c, l, why)| name.starts_with(c) && line.starts_with(l) && !why.is_empty()),
            "{name}: `{line}` names no reason no stay cures it"
        );
        assert!(!cured, "{name}: `{line}` is cured by staying everything");
    }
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

#[test]
fn wb3_nested_opening_one_site_converges_in_every_observer_order() {
    // One opening, attributed only under `-DX`: `namespace [[deprecated]] acme::v2` is
    // ill-formed, so `-DX` refuses `nested_opening`; `-DY1` and `-DY2` see other
    // movers. With `pin none` the `-DX` refusal absorbed the other observers' pins and
    // the run stopped; it must now converge, in every order of the observers.
    let a = concat!(
        "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n",
        "#define OPEN(N) namespace ATTR N {\n",
        "OPEN(legacy)\n",
        "#ifdef Y1\ninline int m() { return 1; }\n#endif\n",
        "#ifdef Y2\ninline int n() { return 2; }\n#endif\n",
        "inline int k() { return 3; }\n",
        "}\n",
    );
    let orders: [&[(&str, &[&str])]; 3] = [
        &[("a.cpp", &["-DX"]), ("a.cpp", &["-DY1"]), ("a.cpp", &["-DY2"])],
        &[("a.cpp", &["-DY1"]), ("a.cpp", &["-DX"]), ("a.cpp", &["-DY2"])],
        &[("a.cpp", &["-DY1"]), ("a.cpp", &["-DY2"]), ("a.cpp", &["-DX"])],
    ];
    let mut finals = BTreeSet::new();
    for (i, o) in orders.iter().enumerate() {
        let name = format!("wb3-one-site-order{i}");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", a)], Some(o));
        assert_converged(&name, &lp, Some(o));
        finals.insert((lp.rounds, lp.policy.clone(), post(&lp, "a.cpp")));
    }
    assert_eq!(finals.len(), 1, "the observer order changed the outcome: {finals:?}");
}

#[test]
fn wb3_nested_opening_without_local_movers_keeps() {
    // An inline root whose only member stays: no mover is local, so the opening
    // votes `keep` (W4) instead of refusing; nothing is edited.
    let a = "inline namespace legacy {\ninline int s() { return 0; }\n}\n";
    let lp = pin_loop("wb3-keep", &multi(), "stay legacy::s()\n", &[("a.cpp", a)], None);
    assert_converged("wb3-keep", &lp, None);
    assert_eq!(lp.rounds, 1);
    assert_eq!(post(&lp, "a.cpp"), a);
}

// ---------------------------------------------------------------------------
// WB1: `inline_mismatch` at the root, both directions.

#[test]
fn wb1_inline_mismatch_reverse_destination_inline_in_read_only_dependency() {
    // `inline namespace acme` in a dependency; renaming the non-inline root would
    // reopen it as non-inline (a lookup change, `-Winline-namespace-reopened-noninline`).
    let dep = "#pragma once\ninline namespace acme {\nint x;\n}\n";
    let a = "#include \"dep/acme.h\"\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    let files = [("dep/acme.h", dep), ("a.cpp", a)];
    let lp = pin_loop("wb1-reverse-dep", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()".to_owned()])
    );
    assert_converged("wb1-reverse-dep", &lp, None);
    assert_eq!(lp.rounds, 2);
    assert_eq!(post(&lp, "a.cpp"), a);
}

#[test]
fn wb1_inline_mismatch_forward_destination_non_inline_in_read_only_dependency() {
    // `namespace acme` in a dependency; renaming the inline root would reopen it as
    // inline: "non-inline namespace cannot be reopened as inline".
    let dep = "#pragma once\nnamespace acme {\nint x;\n}\n";
    let a = "#include \"dep/acme.h\"\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let files = [("dep/acme.h", dep), ("a.cpp", a)];
    let lp = pin_loop("wb1-forward-dep", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()".to_owned()])
    );
    assert_converged("wb1-forward-dep", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a);
}

#[test]
fn wb1_inline_mismatch_forward_in_the_same_file_and_only_in_one_observer() {
    // The destination is declared in the owned file itself, and in a second case
    // only under `-DD`: one observer seeing it refuses for all.
    let a =
        "namespace acme {\nint x;\n}\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let lp = pin_loop("wb1-forward-same-file", &rule(), "", &[("a.cpp", a)], None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:4:1 pin legacy::f()".to_owned()])
    );
    assert_converged("wb1-forward-same-file", &lp, None);

    let dep = "#pragma once\nnamespace acme {\nint x;\n}\n";
    let a = concat!(
        "#ifdef D\n#include \"dep/acme.h\"\n#endif\n",
        "inline namespace legacy {\ninline int f() { return 1; }\n}\n",
    );
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("a.cpp", &["-DD"])];
    let lp = pin_loop(
        "wb1-forward-one-config",
        &rule(),
        "",
        &[("dep/acme.h", dep), ("a.cpp", a)],
        Some(obs),
    );
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:4:1 pin legacy::f()".to_owned()])
    );
    assert_converged("wb1-forward-one-config", &lp, Some(obs));
}

#[test]
fn wb1_matching_inline_ness_renames() {
    // Same inline-ness both ways: the rename is sound and goes ahead.
    let dep = "#pragma once\ninline namespace acme {\nint x;\n}\n";
    let a = "#include \"dep/acme.h\"\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let lp = pin_loop("wb1-both-inline", &rule(), "", &[("dep/acme.h", dep), ("a.cpp", a)], None);
    assert_converged("wb1-both-inline", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a.replace("legacy", "acme"));

    let dep = "#pragma once\nnamespace acme {\nint x;\n}\n";
    let a = "#include \"dep/acme.h\"\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    let lp = pin_loop("wb1-both-plain", &rule(), "", &[("dep/acme.h", dep), ("a.cpp", a)], None);
    assert_converged("wb1-both-plain", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a.replace("legacy", "acme"));
}

#[test]
fn wb1_inline_prefix_of_a_multi_component_destination() {
    // `--to acme::v2` writes `namespace acme::v2 {`, which reopens `acme` as
    // non-inline: an inline `acme` in a dependency refuses.
    let dep = "#pragma once\ninline namespace acme {\nint x;\n}\n";
    let a = "#include \"dep/acme.h\"\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    let lp = pin_loop("wb1-prefix", &multi(), "", &[("dep/acme.h", dep), ("a.cpp", a)], None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()".to_owned()])
    );
    assert_converged("wb1-prefix", &lp, None);
}

// ---------------------------------------------------------------------------
// WB2: `--to` names something other than a namespace.

fn assert_to_not_namespace(name: &str, r: &MigrateRule, files: &[(&str, &str)], what: &str) {
    let lp = pin_loop(name, r, "", files, None);
    let End::FoldError(e) = &lp.end else {
        panic!("{name}: expected to_not_namespace, got {:?}: {:?}", lp.end, lp.refusals);
    };
    assert!(e.contains("to_not_namespace") && e.contains(what), "{name}: {e}");
    assert_eq!(lp.rounds, 1, "{name}: refused at the rule, before any edit");
}

#[test]
fn wb2_to_names_a_non_namespace() {
    let legacy = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let cases: &[(&str, &str, &str)] = &[
        ("class", "struct acme {};\n", "`acme` is a class"),
        ("typedef", "typedef int acme;\n", "`acme` is a typedef"),
        ("alias", "using acme = int;\n", "`acme` is an alias declaration"),
        ("variable", "int acme;\n", "`acme` is a variable"),
        ("function", "void acme();\n", "`acme` is a function"),
        ("namespace-alias", "namespace other {}\nnamespace acme = other;\n", "namespace alias"),
        ("enum", "enum acme { e0 };\n", "`acme` is an enumeration"),
        ("scoped-enum", "enum class acme { e0 };\n", "enumeration"),
        ("enumerator", "enum E { acme };\n", "enumerator"),
        ("concept", "template <class T> concept acme = true;\n", "concept"),
        ("class-template", "template <class T> struct acme {};\n", "class"),
        ("through-inline", "inline namespace v1 {\nnamespace acme {}\n}\n", "inline or unnamed"),
        ("through-unnamed", "namespace {\nnamespace acme {}\n}\n", "inline or unnamed"),
    ];
    for (tag, decl, what) in cases {
        let a = format!("{decl}{legacy}");
        assert_to_not_namespace(&format!("wb2-{tag}"), &rule(), &[("a.cpp", &a)], what);
    }
    // A prefix that is a namespace and a last component that is not.
    let a = format!("namespace acme {{\nstruct v2 {{}};\n}}\n{legacy}");
    assert_to_not_namespace("wb2-component", &multi(), &[("a.cpp", &a)], "`acme::v2` is a class");
    // A prefix that is not a namespace.
    let a = format!("struct acme {{}};\n{legacy}");
    assert_to_not_namespace("wb2-prefix", &multi(), &[("a.cpp", &a)], "`acme` is a class");
    // In a read-only dependency.
    let dep = "#pragma once\nstruct acme {};\n";
    let a = format!("#include \"dep/acme.h\"\n{legacy}");
    assert_to_not_namespace("wb2-dep", &rule(), &[("dep/acme.h", dep), ("a.cpp", &a)], "class");
}

#[test]
fn wb2_names_that_are_not_members_of_the_destination_s_parent_do_not_refuse() {
    // A class member, a block-scope variable, a member of another namespace and a
    // scoped enumerator named `acme` name nothing at global scope: the run renames.
    let legacy = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let decls = [
        "struct S { int acme; };\n",
        "inline int g() { int acme = 0; return acme; }\n",
        "namespace other { int acme; }\n",
        "enum class E { acme };\n",
        "namespace acme {}\n",
    ];
    for (i, decl) in decls.iter().enumerate() {
        let a = format!("{decl}{legacy}");
        let name = format!("wb2-not-a-member-{i}");
        let lp = pin_loop(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int f()"), "{name}");
    }
}

// ---------------------------------------------------------------------------
// SF-B1: the three views of one header.

#[test]
fn sf_b1_three_views_of_one_header_converge_in_two_rounds() {
    // `x.h` read at global scope (a.cpp), inside `namespace other` (b.cpp) and inside
    // `namespace legacy` (c.cpp, as `legacy::legacy`). Round 1 refuses
    // `include_split` pinning both views' `f`; round 2 converges with nothing moved.
    let x = "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\nint ua() { return legacy::f(); }\n";
    let b = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    let c = "namespace legacy {\n#include \"x.h\"\n}\nint uc() { return legacy::legacy::f(); }\n";
    let files = [("x.h", x), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)];
    let lp = pin_loop("sf-b1-three-views", &rule(), "", &files, None);
    assert_converged("sf-b1-three-views", &lp, None);
    assert_eq!(lp.rounds, 2, "{:?}", lp.refusals);
    let (none, pins) = pins_of(&lp.pins[0]);
    assert!(!none);
    assert!(pins.contains(&"legacy::f()".to_owned()), "{pins:?}");
    assert!(pins.contains(&"legacy::legacy::f()".to_owned()), "{pins:?}");
    assert_eq!(post(&lp, "x.h"), x);
}

// ---------------------------------------------------------------------------
// SF-B2: basis refusals this package does not plan fail the run closed.

fn assert_unplanned(name: &str, lp: &Loop, site: &str, kind: &str) {
    let End::PlanError(e) = &lp.end else {
        panic!("{name}: expected unplanned_refusal, got {:?}: {:?}", lp.end, lp.refusals);
    };
    assert!(e.contains("unplanned_refusal"), "{name}: {e}");
    assert!(e.contains(site), "{name}: {e}");
    assert!(e.contains(&format!("refuse({kind})")), "{name}: {e}");
}

#[test]
fn sf_b2_member_level_include_split_fails_closed() {
    // A member-level `#include` inside the root: the fold refuses `include_split` at
    // the include; renaming the root would move `s`, which the user asked to keep.
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\n#include \"inc.h\"\ninline int k() { return 2; }\n}\n";
    let lp = pin_loop(
        "sf-b2-member",
        &rule(),
        "stay legacy::s()\n",
        &[("inc.h", inc), ("a.cpp", a)],
        None,
    );
    assert_unplanned("sf-b2-member", &lp, "a.cpp:2:1", "include_split");
}

#[test]
fn sf_b2_nested_opening_read_under_two_views_fails_closed() {
    // `sub.h`'s opening is `legacy::sub` in a.cpp and `legacy::w::sub` in b.cpp; both
    // roots are renamed, so `s`, asked to stay, would move with them.
    let sub = "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n";
    let a = "namespace legacy {\n#include \"sub.h\"\n}\nint ua() { return legacy::sub::f(); }\n";
    let b = "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\nint ub() { return legacy::w::sub::f(); }\n";
    let files = [("sub.h", sub), ("a.cpp", a), ("b.cpp", b)];
    let lp = pin_loop("sf-b2-nested", &rule(), "stay legacy::sub::s()\n", &files, None);
    // What fails closed is the member-level `#include` of the two-view header inside
    // a.cpp's renamed root; the nested opening's own refusal is planned at its anchor.
    assert_unplanned("sf-b2-nested", &lp, "a.cpp:2:1", "include_split");
}

#[test]
fn sf_b2_refusals_inside_a_root_that_is_not_renamed_wait() {
    // A header root refused at its opening (`include_split`, two views) holds a nested
    // opening refused too: nothing moves this round, so the nested refusal waits and
    // the loop converges.
    let x = "namespace legacy {\nnamespace sub {\ninline int f() { return 1; }\n}\n}\n";
    let a = "#include \"x.h\"\nint ua() { return 0; }\n";
    let b =
        "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::sub::f(); }\n";
    let files = [("x.h", x), ("a.cpp", a), ("b.cpp", b)];
    let lp = pin_loop("sf-b2-waits", &rule(), "", &files, None);
    assert_converged("sf-b2-waits", &lp, None);
    assert_eq!(post(&lp, "x.h"), x);
}

// ---------------------------------------------------------------------------
// SF-B3: a block refusal with an empty pin set is an error, never a skip.

struct TestStore(BTreeMap<Digest, Vec<u8>>);

impl BlobSink for TestStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.0.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.0.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for TestStore {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(id).cloned())
    }
}

struct TestFiles(BTreeMap<Vec<u8>, Vec<u8>>);

impl FileSource for TestFiles {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(path).cloned())
    }
}

struct TestShards(Vec<(Digest, Vec<u8>)>);

impl Shards for TestShards {
    fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[i].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, i: usize) -> Digest {
        self.0[i].0
    }
}

/// Folds `src` as `a.cpp` under `rule()`, lets `patch` change `a.cpp`'s basis
/// part, and plans the unit under the patched basis.
fn plan_patched(
    tag: &str,
    src: &str,
    patch: impl FnOnce(&mut FileBasisPart),
) -> Result<(), String> {
    plan_observer(tag, &[("a.cpp", src)], "a.cpp", patch).map(|_| ())
}

/// Folds `files` (every `.cpp` an observer) under `rule()`, lets `patch` change
/// `a.cpp`'s basis part (when it has one), and plans the observer `which` alone
/// under that basis.
fn plan_observer(
    tag: &str,
    files: &[(&str, &str)],
    which: &str,
    patch: impl FnOnce(&mut FileBasisPart),
) -> Result<MigratePlan, String> {
    plan_observer_with(tag, &rule(), files, which, patch)
}

/// [`plan_observer`] under the rule `r`.
fn plan_observer_with(
    tag: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    which: &str,
    patch: impl FnOnce(&mut FileBasisPart),
) -> Result<MigratePlan, String> {
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), tag, &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let abs_a = format!("{root_str}/a.cpp").into_bytes();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let parse = |phase_round: u64| {
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        (opts, phase_round)
    };

    let mut store = TestStore(BTreeMap::new());
    let mut shards = Vec::new();
    let mut planned = None;
    for &(name, _) in files
        .iter()
        .filter(|(n, _)| std::path::Path::new(n).extension().is_some_and(|e| e == "cpp"))
    {
        let obs = tree.observer(name, "c++20", &[&format!("-I{root_str}")]);
        let (obs_c, own_c, r_c) = (obs.clone(), ownership.clone(), r.clone());
        let (mut map_shard, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let (opts, round) = parse(0);
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, round, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    extract_facts(unit, &r_c, &own_c, &sp)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        let facts = facts.unwrap().unwrap();
        map_shard.facts = Some(publish_facts(&facts, &mut store).unwrap());
        shards.push((obs.id, map_shard.to_bytes()));
        if name == which {
            planned = Some(obs);
        }
    }
    let obs = planned.expect("`which` is an observer");
    let shards = TestShards(shards);
    let files = TestFiles(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let mut opts = FoldOptions::new(r.clone());
    opts.policy = Policy::parse("").unwrap();
    let out = fold(&shards, &store, &files, &mut opts).unwrap();

    let mut basis = out.basis.clone();
    let mut parts = out.parts_bytes.clone();
    if let Some(slot) = basis.files.iter_mut().find(|r| r.file == abs_a) {
        let mut part = FileBasisPart::from_bytes(&parts[&slot.part]).unwrap();
        patch(&mut part);
        let bytes = part.to_bytes();
        slot.part = content_digest(&bytes);
        parts.insert(slot.part, bytes);
    }

    let req_id = content_digest(tag.as_bytes());
    let r_p = r.clone();
    let (_, plan) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let (opts, round) = parse(1);
            slip_kiln::parse_observer_with(&obs, Phase::Map, round, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let sites = Sites::new(unit, &ownership);
                let fref = |f: FileId| sites.file_ref(f);
                let mut cap = common::migrate_driver::TestEmptyCapture;
                plan_unit(unit, &r_p, &ownership, req_id, &basis, &parts, &fref, &sp, &mut cap)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    plan.expect("the observer parsed a unit")
}

#[test]
fn sf_b3_block_refusals_with_only_empty_pin_sets_are_an_error() {
    let src = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    // Unpatched, the block renames.
    plan_patched("sf-b3-baseline", src, |_| {}).unwrap();
    // A block-level refusal with an empty pin set: the plan must not skip it (and
    // so rename the opening), it must fail.
    let err = plan_patched("sf-b3-empty-pins", src, |part| {
        let b = &mut part.blocks[0];
        b.refusals = vec![BlockRefusal {
            lo: b.open_offset,
            hi: b.close_offset,
            kind: BlockRefusalKind::IncludeSplit,
            pins: Vec::new(),
        }];
    })
    .unwrap_err();
    assert!(err.contains("empty pin set") && err.contains("a.cpp:1:1"), "{err}");
}

#[test]
fn sf_b3_nested_opening_refusals_with_only_empty_pin_sets_are_an_error() {
    // The same at a nested opening of a renamed root (`namespace sub` at a.cpp:2:1).
    let src = "namespace legacy {\nnamespace sub {\ninline int f() { return 1; }\n}\n}\n";
    plan_patched("sf-b3-nested-baseline", src, |_| {}).unwrap();
    let err = plan_patched("sf-b3-nested-empty-pins", src, |part| {
        let b = part
            .blocks
            .iter_mut()
            .find(|b| b.open_offset == 19)
            .expect("the nested opening has a block decision");
        b.refusals = vec![BlockRefusal {
            lo: b.open_offset,
            hi: b.close_offset,
            kind: BlockRefusalKind::IncludeSplit,
            pins: Vec::new(),
        }];
    })
    .unwrap_err();
    assert!(err.contains("empty pin set") && err.contains("a.cpp:2:1"), "{err}");
}

#[test]
fn sf_b2_refusal_of_a_block_that_needs_no_rename_fails_closed() {
    // A block every unit of which stays (`AllStayers`) is kept; a basis refusal in it
    // is not one this package plans, so the run fails closed rather than vote `keep`
    // over it.
    let src = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let err = plan_patched("sf-b2-all-stayers", src, |part| {
        let b = &mut part.blocks[0];
        let pins = vec![content_digest(b"legacy::f()")];
        b.disposition = BlockDisposition::AllStayers;
        b.refusals = vec![BlockRefusal {
            lo: b.open_offset,
            hi: b.close_offset,
            kind: BlockRefusalKind::IncludeSplit,
            pins,
        }];
    })
    .unwrap_err();
    assert!(err.contains("unplanned_refusal") && err.contains("refuse(include_split)"), "{err}");
    assert!(err.contains("a.cpp:1:1"), "{err}");
}

#[test]
fn sf_b1_every_observer_of_a_refused_opening_writes_the_basis_pin_set() {
    // The three views of `x.h` (SF-B1). The observer that reads `x.h`'s opening as
    // a root (a.cpp) has only `legacy::f` as a local mover, but its claim at the
    // opening carries the basis pin set (both views' `f`), the same set the
    // observer that reads it nested (c.cpp) writes: a site's pin set does not depend
    // on which observers plan it.
    let x = "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\nint ua() { return legacy::f(); }\n";
    let b = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";
    let c = "namespace legacy {\n#include \"x.h\"\n}\nint uc() { return legacy::legacy::f(); }\n";
    let files = [("x.h", x), ("a.cpp", a), ("b.cpp", b), ("c.cpp", c)];
    let split = |which: &str| -> Vec<usize> {
        let plan =
            plan_observer(&format!("sf-b1-observer-{which}"), &files, which, |_| {}).unwrap();
        plan.pins
            .unwrap_or_default()
            .iter()
            .filter(|e| e.reasons.contains(&Reason::IncludeSplit))
            .map(|e| e.pins.len())
            .collect()
    };
    assert_eq!(split("a.cpp"), [2]);
    assert_eq!(split("c.cpp"), [2]);
}

#[test]
fn sf_b2_member_refusal_in_a_renamed_root_is_an_error_at_the_map() {
    // The basis holds a member-level refusal inside a root that is renamed.
    let src = "namespace legacy {\ninline int f() { return 1; }\ninline int g() { return 2; }\n}\n";
    let err = plan_patched("sf-b2-member-patched", src, |part| {
        let b = &mut part.blocks[0];
        let lo = b.body_lo + 1;
        b.refusals = vec![BlockRefusal {
            lo,
            hi: lo + 1,
            kind: BlockRefusalKind::MacroBody,
            pins: Vec::new(),
        }];
    })
    .unwrap_err();
    assert!(err.contains("unplanned_refusal") && err.contains("refuse(macro_body)"), "{err}");
}

// ---------------------------------------------------------------------------
// N-B1 and N-B2: what a pin and a refusal render.

#[test]
fn n_b1_an_inline_root_s_pins_name_what_stay_names() {
    // `inline namespace legacy { f }` displays `f()`; the pin renders `legacy::f()`,
    // which `stay` accepts. A nested namespace under the inline root renders as the
    // policy index has it.
    let a = concat!(
        "inline namespace legacy {\n",
        "inline int f() { return 1; }\n",
        "namespace sub {\ninline int g() { return 2; }\n}\n",
        "}\n",
    );
    let lp = pin_loop("n-b1", &multi(), "", &[("a.cpp", a)], None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(nested_opening) a.cpp:1:1 pin legacy::f(), sub::g()".to_owned()])
    );
    assert_converged("n-b1", &lp, None);
    assert_eq!(lp.rounds, 2);

    // The edit set's subjects display by the same name (what `slip migrate` prints
    // when no ownership fact names the key).
    let res =
        run_inline_case("n-b1-subjects", multi(), "", &[("a.cpp", a)], &[], "refused", &[], None)
            .unwrap();
    let set = res.edit_set.as_ref().unwrap();
    let shown: BTreeSet<&str> = set.subjects.iter().map(|s| s.display.as_str()).collect();
    assert!(shown.contains("legacy::f()") && !shown.contains("f()"), "{shown:?}");
}

#[test]
fn n_b2_two_refusals_at_one_site_render_both_reasons() {
    // One observer refuses the header root's opening for `include_split` (two views)
    // and `nested_opening` (inline root, multi-component `--to`).
    let x = "#pragma once\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\n";
    let b = "namespace other {\n#include \"x.h\"\n}\n";
    let files = [("x.h", x), ("a.cpp", a), ("b.cpp", b)];
    let lp = pin_loop("n-b2-one-observer", &multi(), "", &files, None);
    let first = &lp.refusals[0];
    assert!(first.iter().any(|l| l.starts_with("refuse(include_split) x.h:2:1 ")), "{first:?}");
    assert!(first.iter().any(|l| l.starts_with("refuse(nested_opening) x.h:2:1 ")), "{first:?}");
    assert_converged("n-b2-one-observer", &lp, None);
    let set = lp.last.as_ref().unwrap();
    assert!(set.edit_set.as_ref().unwrap().pins.is_empty());

    // Two observers: `-DX` refuses `inline_mismatch` (an inline root, a non-inline
    // `acme` in a dependency), the other `crossing` (the name is a macro argument);
    // both reasons reach the edit set's pin entry. (Until fix round 3 this was
    // `nested_opening` under `-DX`; that is now a basis refusal every observer
    // writes, below.)
    let a = concat!(
        "#ifdef X\n#include \"dep/acme.h\"\n#define INL inline\n#else\n#define INL\n#endif\n",
        "#define OPEN(N) INL namespace N {\n",
        "OPEN(legacy)\n",
        "inline int k() { return 3; }\n",
        "}\n",
    );
    let files = [("a.cpp", a), ("dep/acme.h", "#pragma once\nnamespace acme { inline int x; }\n")];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("a.cpp", &[])];
    let lp = pin_loop("n-b2-two-observers", &rule(), "", &files, Some(obs));
    let first = &lp.refusals[0];
    let reasons: BTreeSet<&str> = first.iter().map(|l| &l[..l.find(' ').unwrap()]).collect();
    assert!(reasons.contains("refuse(inline_mismatch)"), "{first:?}");
    assert!(reasons.contains("refuse(crossing)"), "{first:?}");
    assert_converged("n-b2-two-observers", &lp, Some(obs));

    // WC3 (FR3): `nested_opening` is the fold's, pinned to the block's movers across
    // every observer, so both observers write it with the same pins.
    let a = concat!(
        "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n",
        "#define OPEN(N) INL namespace N {\n",
        "OPEN(legacy)\n",
        "inline int k() { return 3; }\n",
        "}\n",
    );
    let lp = pin_loop("n-b2-nested-basis", &multi(), "", &[("a.cpp", a)], Some(obs));
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(nested_opening) a.cpp:7:1 pin legacy::k()".to_owned()])
    );
    assert_converged("n-b2-nested-basis", &lp, Some(obs));
}

#[test]
fn n_b2_pin_entry_carries_every_reason() {
    let x = "#pragma once\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"x.h\"\n";
    let b = "namespace other {\n#include \"x.h\"\n}\n";
    let res = run_inline_case(
        "n-b2-entry",
        multi(),
        "",
        &[("x.h", x), ("a.cpp", a), ("b.cpp", b)],
        &[],
        "refused",
        &[],
        None,
    )
    .unwrap();
    let set = res.edit_set.as_ref().unwrap();
    let r = set
        .refusals
        .iter()
        .find(|r| r.reason == Reason::IncludeSplit)
        .expect("refusal at the opening");
    let reasons = set
        .pin_reasons_of(PinSite::Range(Place { file: r.file.unwrap(), lo: r.lo, hi: r.hi }))
        .unwrap();
    assert_eq!(reasons, [Reason::IncludeSplit, Reason::NestedOpening]);
    // The refusal itself carries the least of them.
    assert_eq!(r.reason, Reason::IncludeSplit);
}

// ---------------------------------------------------------------------------
// Variant probes of the class (FR2): every case runs the loop to its end and
// compiles the final image (the post-image when the run converged, otherwise
// the pre-image, since a refused run applies nothing).

/// Runs the loop and compiles its final image; returns the end, the rounds and
/// the final policy for the assertions.
fn probe(name: &str, r: &MigrateRule, policy: &str, files: &[(&str, &str)], obs: Obs<'_>) -> Loop {
    let lp = pin_loop(name, r, policy, files, obs);
    let image: BTreeMap<String, Vec<u8>> = match (&lp.end, &lp.last) {
        (End::Converged, Some(last)) => last.actual_post.clone(),
        _ => files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect(),
    };
    let compiled = compile(name, &image, obs);
    let posts: Vec<String> = match &lp.last {
        Some(last) if lp.end == End::Converged => last
            .actual_post
            .iter()
            .filter(|(k, _)| !k.starts_with("dep/"))
            .map(|(k, v)| format!("{k}:\n{}", String::from_utf8_lossy(v)))
            .collect(),
        _ => Vec::new(),
    };
    eprintln!(
        "PROBE {name}: end={:?} rounds={} policy={:?} refusals={:?} clang={:?}\n{}",
        lp.end,
        lp.rounds,
        lp.policy,
        lp.refusals,
        compiled,
        posts.join("")
    );
    compiled.unwrap();
    lp
}

/// The note on every probe whose block is mixed: WP-193 writes the rename half
/// of M3 only, so the stayer is inside the renamed block until WP-194's wraps
/// (`docs/wp/WP-193.md` M3; `move-mixed-block-header-renamed`).
const MIXED: &str = "mixed block: rename half only, the stayer's wrap is WP-194's";

fn assert_fold_refused(name: &str, lp: &Loop, what: &str) {
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("to_not_namespace") && e.contains(what)),
        "{name}: {:?}",
        lp.end
    );
    assert_eq!(lp.rounds, 1, "{name}");
}

fn assert_renamed_mixed(name: &str, lp: &Loop, file: &str, renamed: &str) {
    assert_eq!(lp.end, End::Converged, "{name}: {MIXED}: {:?}", lp.refusals);
    assert_eq!(lp.rounds, 1, "{name}");
    assert!(post(lp, file).contains(renamed), "{name}: {MIXED}: {}", post(lp, file));
}

#[test]
fn probe_stay_on_a_member_of_an_included_header_s_own_opening() {
    // The header's own opening is mixed; a.cpp's is all movers. (A member-level
    // `#include` instead fails closed: `sf_b2_member_level_include_split_fails_closed`.)
    let inc = "#pragma once\nnamespace legacy {\ninline int s() { return 0; }\ninline int m() { return 1; }\n}\n";
    let a = "#include \"inc.h\"\nnamespace legacy {\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-inc", &rule(), "stay legacy::s()\n", &[("inc.h", inc), ("a.cpp", a)], None);
    assert_renamed_mixed("p-inc", &lp, "inc.h", "namespace acme {\ninline int s()");
    assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int k()"));
}

#[test]
fn probe_stay_on_a_member_of_a_nested_namespace() {
    let a = "namespace legacy {\nnamespace sub {\ninline int s() { return 0; }\ninline int f() { return 1; }\n}\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-nested", &rule(), "stay legacy::sub::s()\n", &[("a.cpp", a)], None);
    assert_renamed_mixed("p-nested", &lp, "a.cpp", "namespace acme {\nnamespace sub {");
    // The nested namespace's only member stays: `sub` is all stayers, the root mixed.
    let a = "namespace legacy {\nnamespace sub {\ninline int s() { return 0; }\n}\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-nested-only", &rule(), "stay legacy::sub::s()\n", &[("a.cpp", a)], None);
    assert_renamed_mixed("p-nested-only", &lp, "a.cpp", "namespace acme {\nnamespace sub {");
}

#[test]
fn probe_stay_on_a_macro_made_declaration() {
    let a = "#define DECL(n, v) inline int n() { return v; }\nnamespace legacy {\nDECL(s, 0)\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-macro", &rule(), "stay legacy::s()\n", &[("a.cpp", a)], None);
    assert_renamed_mixed("p-macro", &lp, "a.cpp", "namespace acme {\nDECL(s, 0)");
    // Every member stays: the block is kept.
    let a = "#define DECL(n, v) inline int n() { return v; }\nnamespace legacy {\nDECL(s, 0)\n}\n";
    let lp = probe("p-macro-all", &rule(), "stay legacy::s()\n", &[("a.cpp", a)], None);
    assert_converged("p-macro-all", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a);
    // A macro-made opening (a read-only macro): `macro_body` pins the mover; once it
    // stays, the block is all stayers and the run converges with nothing edited.
    let dep = "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n";
    let a = "#include \"dep/ns.h\"\nDEP_BEGIN_NS\ninline int mover() { return 1; }\nDEP_END_NS\n";
    let lp = probe("p-macro-opening", &rule(), "", &[("dep/ns.h", dep), ("a.cpp", a)], None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(macro_body) a.cpp:2:1 pin legacy::mover()".to_owned()])
    );
    assert_converged("p-macro-opening", &lp, None);
    assert_eq!((lp.rounds, post(&lp, "a.cpp")), (2, a.to_owned()));
}

#[test]
fn probe_stay_on_a_friend_and_on_an_enumerator() {
    // `g(C{})` inside moving `k()` is `Lookup::Both` failing R2(b) (`g` and
    // its befriending class `C` stay, `k()` moves). WP-195 FR2 ruling 9: ADL on
    // the staying `C` still finds the staying `g`, so the call keeps. But the
    // block is mixed: until WP-194's wraps the stayers are renamed with it, so
    // since WP-195 FR4 (N-D2 guard) the rows naming or written in them refuse
    // `stay_not_honoured`, pinning the block's mover `k()`; round 2 converges
    // with the block kept as written.
    let a = "namespace legacy {\nstruct C { friend int g(C); };\ninline int g(C) { return 1; }\ninline int k() { return g(C{}); }\n}\n";
    let lp = pin_loop("p-friend", &rule(), "stay legacy::g(legacy::C)\n", &[("a.cpp", a)], None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from([
            "refuse(unsupported_role) a.cpp:2:25 pin legacy::k()".to_owned(),
            "refuse(unsupported_role) a.cpp:3:14 pin legacy::k()".to_owned(),
            "refuse(unsupported_role) a.cpp:4:27 pin legacy::k()".to_owned(),
        ])
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "{:?}", lp.refusals);
    assert_eq!(post(&lp, "a.cpp"), a);
    // An enumerator is not a unit; its enumeration is.
    let a = "namespace legacy {\nenum E { e0, e1 };\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-enum", &rule(), "stay legacy::E\n", &[("a.cpp", a)], None);
    assert_renamed_mixed("p-enum", &lp, "a.cpp", "namespace acme {\nenum E");
}

#[test]
fn probe_observers_disagree_on_whether_a_member_exists() {
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("a.cpp", &[])];
    let a = "namespace legacy {\n#ifdef X\ninline int s() { return 0; }\n#endif\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-exists", &rule(), "stay legacy::s()\n", &[("a.cpp", a)], Some(obs));
    assert_renamed_mixed("p-exists", &lp, "a.cpp", "namespace acme {\n#ifdef X");
    // The member only one observer sees is its block's only member: the other observer
    // sees a skipped group, but the first reads it, so the group is not unread and the
    // block is all stayers, kept (`spec/migrate.md` §4.4; fix round 4, OPEN-2: before,
    // the OR of the readings' skipped groups made it mixed and moved the stayer).
    let a = "namespace legacy {\n#ifdef X\ninline int s() { return 0; }\n#endif\n}\nnamespace legacy {\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-exists-only", &rule(), "stay legacy::s()\n", &[("a.cpp", a)], Some(obs));
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "p-exists-only: {:?}", lp.refusals);
    assert_eq!(
        post(&lp, "a.cpp"),
        a.replacen("}\nnamespace legacy {\ninline int k", "}\nnamespace acme {\ninline int k", 1)
    );
}

#[test]
fn probe_an_inline_root_with_a_nested_inline_namespace() {
    let a =
        "inline namespace legacy {\ninline namespace v1 {\ninline int f() { return 1; }\n}\n}\n";
    let lp = probe("p-inline-inline", &rule(), "", &[("a.cpp", a)], None);
    assert_converged("p-inline-inline", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a.replace("namespace legacy", "namespace acme"));
    // A multi-component `--to` cannot be written on an inline opening: `nested_opening`
    // pins the nested member, which then stays, and the block is kept.
    let lp = probe("p-inline-inline-multi", &multi(), "", &[("a.cpp", a)], None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(nested_opening) a.cpp:1:1 pin legacy::v1::f()".to_owned()])
    );
    assert_converged("p-inline-inline-multi", &lp, None);
    assert_eq!((lp.rounds, post(&lp, "a.cpp")), (2, a.to_owned()));
    // The pin's name is the one `stay` takes.
    let lp =
        probe("p-inline-inline-stay", &rule(), "stay legacy::v1::f()\n", &[("a.cpp", a)], None);
    assert_converged("p-inline-inline-stay", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a);
}

#[test]
fn probe_to_names_an_enum_or_concept_under_a_namespace() {
    let legacy = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = format!("namespace acme {{\nenum class v2 {{ x }};\n}}\n{legacy}");
    let lp = probe("p-to-enum", &multi(), "", &[("a.cpp", &a)], None);
    assert_fold_refused("p-to-enum", &lp, "`acme::v2` is an enumeration");
    let a = format!("namespace acme {{\ntemplate <class T> concept v2 = true;\n}}\n{legacy}");
    let lp = probe("p-to-concept", &multi(), "", &[("a.cpp", &a)], None);
    assert_fold_refused("p-to-concept", &lp, "`acme::v2` is a concept");
}

#[test]
fn probe_destination_declared_only_under_a_skipped_if() {
    let legacy = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    // No observer takes the group: nothing sees the class, and the run renames (the
    // configuration with `-DD` is not observed; that is coverage, `09` §5.2 / §13).
    let a = format!("#ifdef D\nstruct acme {{}};\n#endif\n{legacy}");
    let lp = probe("p-skipped-none", &rule(), "", &[("a.cpp", &a)], None);
    assert_converged("p-skipped-none", &lp, None);
    assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int f()"));
    // One observer of two takes it: that observer refuses for all.
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DD"]), ("a.cpp", &[])];
    let lp = probe("p-skipped-one", &rule(), "", &[("a.cpp", &a)], Some(obs));
    assert_fold_refused("p-skipped-one", &lp, "`acme` is a class");
    // An inline destination under the group, one observer of two.
    let a = format!("#ifdef D\ninline namespace acme {{}}\n#endif\n{legacy}");
    let lp = probe("p-skipped-inline", &rule(), "", &[("a.cpp", &a)], Some(obs));
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:4:1 pin legacy::f()".to_owned()])
    );
    assert_converged("p-skipped-inline", &lp, Some(obs));
    assert_eq!((lp.rounds, post(&lp, "a.cpp")), (2, a.clone()));
}

#[test]
fn sf_b2_nested_opening_s_own_refusal_is_planned_at_its_anchor() {
    // `sub.h` is read only nested, as `legacy::sub` (a.cpp) and `legacy::w::sub` (b.cpp):
    // its views disagree, so the fold refuses `include_split` at its opening. Neither TU
    // reads it as a root; each plans the refusal at the nested opening's anchor with
    // the basis pins, rather than drop it while renaming the roots around it.
    let sub = "namespace sub {\ninline int f() { return 1; }\n}\n";
    let a = "namespace legacy {\n#include \"sub.h\"\n}\n";
    let b = "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\n";
    let files = [("sub.h", sub), ("a.cpp", a), ("b.cpp", b)];
    let lp = probe("sf-b2-nested-own", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from([
            "refuse(include_split) sub.h:1:1 pin legacy::sub::f(), legacy::w::sub::f()".to_owned()
        ])
    );
    // Once they stay, both roots are all stayers and nothing is edited.
    assert_converged("sf-b2-nested-own", &lp, None);
    assert_eq!(
        (lp.rounds, post(&lp, "a.cpp"), post(&lp, "b.cpp")),
        (2, a.to_owned(), b.to_owned())
    );
}

#[test]
fn sf_b2_member_level_refusal_inside_a_nested_opening_fails_closed() {
    // The member-level `#include` is inside `legacy::sub`, a nested opening of the
    // renamed root: its `include_split` is WP-194's, and the run fails closed.
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int k() { return 2; }\n}\n";
    let files = [("inc.h", inc), ("a.cpp", a)];
    let lp = probe("sf-b2-nested-member", &rule(), "stay legacy::sub::s()\n", &files, None);
    assert_unplanned("sf-b2-nested-member", &lp, "a.cpp:3:1", "include_split");
}

// ---------------------------------------------------------------------------
// Fix round 3. The class: the destination of a block rename is checked against
// less than every way a name can come to mean something else in some observer
// (macros, block-scope declarations, untouched inline declarations, refusals no
// keep contests).

const G: &str = "namespace legacy {\ninline int f() { return 1; }\n}\n";

fn assert_to_is_macro(name: &str, lp: &Loop, component: &str) {
    assert!(
        matches!(&lp.end, End::FoldError(e)
            if e.contains("to_is_macro") && e.contains(&format!("`{component}` is an object-like macro"))),
        "{name}: {:?} {:?}",
        lp.end,
        lp.refusals
    );
    assert_eq!(lp.rounds, 1, "{name}: refused at the rule, before any edit");
}

#[test]
fn wc1_an_object_like_macro_named_like_a_to_component_refuses_the_rule() {
    // An ABI-versioning macro in a read-only dependency: `namespace acme {` would
    // open `acme_v2`.
    let dep = "#pragma once\n#define acme acme_v2\n";
    let a = format!("#include \"dep/abi.h\"\n{G}");
    let lp = probe("wc1-abi-dep", &rule(), "", &[("dep/abi.h", dep), ("a.cpp", &a)], None);
    assert_to_is_macro("wc1-abi-dep", &lp, "acme");
    if let End::FoldError(e) = &lp.end {
        assert!(e.contains("a.cpp@21"), "names the opening: {e}");
    }
    // On the command line.
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-Dacme=other"])];
    let lp = probe("wc1-cmdline", &rule(), "", &[("a.cpp", G)], Some(obs));
    assert_to_is_macro("wc1-cmdline", &lp, "acme");
    // Empty, and with a value.
    for (tag, def) in [("empty", "#define acme\n"), ("one", "#define acme 1\n")] {
        let name = format!("wc1-{tag}");
        let a = format!("{def}{G}");
        let lp = probe(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_to_is_macro(&name, &lp, "acme");
    }
    // In one observer of two, in either order.
    let a = format!("#ifdef M\n#define acme other\n#endif\n{G}");
    for (i, obs) in [
        &[("a.cpp", &[][..]), ("a.cpp", &["-DM"][..])][..],
        &[("a.cpp", &["-DM"][..]), ("a.cpp", &[][..])][..],
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("wc1-one-observer-{i}");
        let lp = probe(&name, &rule(), "", &[("a.cpp", &a)], Some(obs));
        assert_to_is_macro(&name, &lp, "acme");
    }
    // A later component of `--to`.
    let a = format!("#define v2 v3\n{G}");
    let lp = probe("wc1-v2", &multi(), "", &[("a.cpp", &a)], None);
    assert_to_is_macro("wc1-v2", &lp, "v2");
    // Both: the least component is named.
    let a = format!("#define v2 v3\n#define acme x\n{G}");
    let lp = probe("wc1-both", &multi(), "", &[("a.cpp", &a)], None);
    assert_to_is_macro("wc1-both", &lp, "acme");
}

#[test]
fn wc1_macros_that_do_not_expand_in_the_renamed_opening_rename() {
    let cases: &[(&str, String)] = &[
        // A function-like macro does not expand before `{`.
        ("function-like", format!("#define acme(x) x\n{G}")),
        // Defined only after the last rewritten opening.
        ("after", format!("{G}#define acme 1\n")),
        // Ended before the opening.
        ("undef", format!("#define acme 1\n#undef acme\n{G}")),
        // A config header that defines it only under an `#if` no observer takes.
        ("cfg-skipped", format!("#include \"cfg.h\"\n{G}")),
    ];
    let cfg = "#pragma once\n#ifdef ABI2\n#define acme acme_abi2\n#endif\n";
    for (tag, a) in cases {
        let name = format!("wc1-ok-{tag}");
        let lp = probe(&name, &rule(), "", &[("cfg.h", cfg), ("a.cpp", a)], None);
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int f()"), "{name}");
    }
    // `-D` then `-U`: not defined at the opening.
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-Dacme=other", "-Uacme"])];
    let lp = probe("wc1-ok-cmdline-undef", &rule(), "", &[("a.cpp", G)], Some(obs));
    assert_converged("wc1-ok-cmdline-undef", &lp, Some(obs));
    // A multi-component `--from`: the shared parent `legacy` is not respelled, so a
    // macro of that name (here the identity) is not one; `v2` is.
    let r = MigrateRule::parse("legacy::v1", "legacy::v2").unwrap();
    let body = "namespace legacy {\nnamespace v1 {\ninline int f() { return 1; }\n}\n}\n";
    let a = format!("#define legacy legacy\n{body}");
    let lp = probe("wc1-ok-parent", &r, "", &[("a.cpp", &a)], None);
    assert_converged("wc1-ok-parent", &lp, None);
    assert!(post(&lp, "a.cpp").contains("namespace v2 {\ninline int f()"));
    let a = format!("#define v2 v3\n{body}");
    let lp = probe("wc1-tail", &r, "", &[("a.cpp", &a)], None);
    assert_to_is_macro("wc1-tail", &lp, "v2");
    // A block that is not rewritten (every unit stays) at a macro: nothing to expand.
    let a = format!("#define acme 1\n{G}");
    let lp = probe("wc1-ok-all-stay", &rule(), "stay legacy::f()\n", &[("a.cpp", &a)], None);
    assert_converged("wc1-ok-all-stay", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a);
}

#[test]
fn wc1_variants_through_configuration_and_undef() {
    // A config header defines it only under `#if`, which one observer takes.
    let cfg = "#pragma once\n#if defined(ABI2)\n#define acme acme_abi2\n#endif\n";
    let a = format!("#include \"cfg.h\"\n{G}");
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("a.cpp", &["-DABI2"])];
    let lp = probe("wc1-cfg-if", &rule(), "", &[("cfg.h", cfg), ("a.cpp", &a)], Some(obs));
    assert_to_is_macro("wc1-cfg-if", &lp, "acme");
    // A `-U` removes the `-D` in one observer only: the other still refuses.
    let obs: &[(&str, &[&str])] =
        &[("a.cpp", &["-Dacme=other", "-Uacme"]), ("a.cpp", &["-Dacme=other"])];
    let lp = probe("wc1-cmdline-undef-one", &rule(), "", &[("a.cpp", G)], Some(obs));
    assert_to_is_macro("wc1-cmdline-undef-one", &lp, "acme");
    // `#undef` only after the block: defined at the opening.
    let a = format!("#define acme 1\n{G}#undef acme\n");
    let lp = probe("wc1-undef-after", &rule(), "", &[("a.cpp", &a)], None);
    assert_to_is_macro("wc1-undef-after", &lp, "acme");
    // Defined in a header included before the block, then redefined to itself.
    let dep = "#pragma once\n#define acme acme_v2\n";
    let a = format!("#include \"dep/abi.h\"\n#undef acme\n#define acme acme\n{G}");
    let lp = probe("wc1-redefined", &rule(), "", &[("dep/abi.h", dep), ("a.cpp", &a)], None);
    assert_to_is_macro("wc1-redefined", &lp, "acme");
    // Two openings, a macro defined between them: the second one refuses.
    let a = format!("{G}#define acme 1\nnamespace legacy {{\ninline int g() {{ return 2; }}\n}}\n");
    let lp = probe("wc1-between", &rule(), "", &[("a.cpp", &a)], None);
    assert_to_is_macro("wc1-between", &lp, "acme");
    // `push_macro`/`pop_macro` around the block brings it back before the opening.
    let a = format!(
        "#define acme 1\n#pragma push_macro(\"acme\")\n#undef acme\n#pragma pop_macro(\"acme\")\n{G}"
    );
    let lp = probe("wc1-pop", &rule(), "", &[("a.cpp", &a)], None);
    assert_to_is_macro("wc1-pop", &lp, "acme");
}

#[test]
fn wc2_block_scope_declarations_enter_the_innermost_namespace() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "extern-var",
            "inline void g() { extern int acme; }\n",
            "`acme` is a block-scope variable",
        ),
        ("fn-decl", "inline void g() { void acme(); }\n", "`acme` is a block-scope function"),
        (
            "lambda",
            "inline auto lam = [] { extern int acme; return 0; };\n",
            "`acme` is a block-scope variable",
        ),
        (
            "extern-c-fn",
            "extern \"C\" inline void g() { extern int acme; }\n",
            "`acme` is a block-scope variable",
        ),
        (
            "extern-c-block",
            "extern \"C\" { inline void g() { void acme(); } }\n",
            "`acme` is a block-scope function",
        ),
        (
            "friend-in-local-class",
            "inline void g() { void acme(); struct L { friend void acme(); }; }\n",
            "`acme` is a block-scope function",
        ),
        (
            "nested-block",
            "inline void g() { { if (true) { extern int acme; } } }\n",
            "`acme` is a block-scope variable",
        ),
    ];
    for (tag, decl, what) in cases {
        let name = format!("wc2-{tag}");
        let a = format!("{decl}{G}");
        let lp = probe(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_fold_refused(&name, &lp, what);
    }
    // A later component of `--to`, in its prefix namespace.
    let a = format!("namespace acme {{\ninline void g() {{ extern int v2; }}\n}}\n{G}");
    let lp = probe("wc2-component", &multi(), "", &[("a.cpp", &a)], None);
    assert_fold_refused("wc2-component", &lp, "`acme::v2` is a block-scope variable");
    // In a member function: the innermost namespace, not the class.
    let a = format!("struct S {{ void m() {{ extern int acme; }} }};\n{G}");
    let lp = probe("wc2-method", &rule(), "", &[("a.cpp", &a)], None);
    assert_fold_refused("wc2-method", &lp, "`acme` is a block-scope variable");
}

#[test]
fn wc2_block_scope_names_that_stay_in_the_block_rename() {
    let cases: &[(&str, &str)] = &[
        ("local-class", "inline void g() { struct acme {}; }\n"),
        ("local-var", "inline int g() { int acme = 0; return acme; }\n"),
        ("static-local", "inline int g() { static int acme = 0; return acme; }\n"),
        (
            "using",
            "namespace o { inline int acme; }\ninline int g() { using o::acme; return acme; }\n",
        ),
        ("friend-class-in-local-class", "inline void g() { struct L { friend class acme; }; }\n"),
        // In another namespace: it enters that one.
        ("other-ns", "namespace o { inline void g() { extern int acme; } }\n"),
    ];
    for (tag, decl) in cases {
        let name = format!("wc2-ok-{tag}");
        let a = format!("{decl}{G}");
        let lp = probe(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int f()"), "{name}");
    }
}

#[test]
fn wc3_nested_opening_is_pinned_across_observers_and_converges() {
    // `-DX` sees the attributed opening and no member; the other observer renames.
    // The fold refuses `nested_opening` with the block's movers from every observer,
    // so both observers write it; once they stay, nothing is edited.
    let a = concat!(
        "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\n#ifndef X\ninline int f() { return 1; }\n#endif\n}\n",
    );
    let orders: [&[(&str, &[&str])]; 2] =
        [&[("a.cpp", &["-DX"]), ("a.cpp", &[])], &[("a.cpp", &[]), ("a.cpp", &["-DX"])]];
    for (i, o) in orders.iter().enumerate() {
        let name = format!("wc3-attr-{i}");
        let lp = probe(&name, &multi(), "", &[("a.cpp", a)], Some(o));
        assert_eq!(
            lp.refusals[0],
            BTreeSet::from(["refuse(nested_opening) a.cpp:6:1 pin legacy::f()".to_owned()]),
            "{name}"
        );
        assert_converged(&name, &lp, Some(o));
        assert_eq!((lp.rounds, post(&lp, "a.cpp")), (2, a.to_owned()), "{name}");
    }
    // `-DX` sees `k` only; the other `k` and `m`: the pins are both.
    let a = concat!(
        "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\ninline int k() { return 1; }\n",
        "#ifndef X\ninline int m() { return 2; }\n#endif\n}\n",
    );
    let o: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("a.cpp", &[])];
    let lp = probe("wc3-local-pins-then-keep", &multi(), "", &[("a.cpp", a)], Some(o));
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(
            ["refuse(nested_opening) a.cpp:6:1 pin legacy::k(), legacy::m()".to_owned()]
        )
    );
    assert_converged("wc3-local-pins-then-keep", &lp, Some(o));
    assert_eq!((lp.rounds, post(&lp, "a.cpp")), (2, a.to_owned()));
    // The same with `inline` from a configuration macro.
    let a = concat!(
        "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n",
        "INL namespace legacy {\ninline int k() { return 1; }\n",
        "#ifndef X\ninline int m() { return 2; }\n#endif\n}\n",
    );
    // (`INL` empty puts the opening's start at `namespace`: the two readings are two
    // blocks of the basis, so `m` is pinned a round later, by `include_split`.)
    let lp = probe("wc3-inline-config", &multi(), "", &[("a.cpp", a)], Some(o));
    assert_converged("wc3-inline-config", &lp, Some(o));
    assert_eq!(post(&lp, "a.cpp"), a);
    // With no member under `-DX`, its block keeps at the name token, which the
    // other reading's `replace` is at.
    let a = concat!(
        "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n",
        "INL namespace legacy {\n#ifndef X\ninline int m() { return 2; }\n#endif\n}\n",
    );
    for (i, o) in [o, &[("a.cpp", &[][..]), ("a.cpp", &["-DX"][..])][..]].into_iter().enumerate() {
        let name = format!("wc3-inline-config-no-member-{i}");
        let lp = probe(&name, &multi(), "", &[("a.cpp", a)], Some(o));
        if lp.end == End::Converged {
            assert_eq!(post(&lp, "a.cpp"), a, "{name}");
        }
    }
    // The other observer's movers are in a header `-DX` does not include.
    let body = "inline int m() { return 2; }\n";
    let a = concat!(
        "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\n#ifndef X\n#include \"body.h\"\n#endif\n}\n",
    );
    let files = [("body.h", body), ("a.cpp", a)];
    let lp = probe("wc3-movers-in-unincluded-header", &multi(), "", &files, Some(o));
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(nested_opening) a.cpp:6:1 pin legacy::m()".to_owned()])
    );
    assert_converged("wc3-movers-in-unincluded-header", &lp, Some(o));
    assert_eq!((lp.rounds, post(&lp, "a.cpp")), (2, a.to_owned()));
}

#[test]
fn wc3_attribute_variants() {
    // `[[gnu::visibility]]` in one observer, both orders.
    let a = concat!(
        "#ifdef X\n#define ATTR [[gnu::visibility(\"default\")]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\n#ifndef X\ninline int f() { return 1; }\n#endif\n}\n",
    );
    let orders: [&[(&str, &[&str])]; 2] =
        [&[("a.cpp", &["-DX"]), ("a.cpp", &[])], &[("a.cpp", &[]), ("a.cpp", &["-DX"])]];
    for (i, o) in orders.iter().enumerate() {
        let name = format!("wc3-visibility-{i}");
        let lp = probe(&name, &multi(), "", &[("a.cpp", a)], Some(o));
        assert_eq!(
            lp.refusals[0],
            BTreeSet::from(["refuse(nested_opening) a.cpp:6:1 pin legacy::f()".to_owned()]),
            "{name}"
        );
        assert_converged(&name, &lp, Some(o));
        assert_eq!(post(&lp, "a.cpp"), a, "{name}");
    }
    // Alignment attributes in the opening: the GNU ones are accepted and ignored by
    // clang, and refuse; `alignas` is ill-formed on a namespace (clang: "'alignas'
    // attribute only applies to variables, data members and tag types"), which Kiln
    // does not diagnose (a Kiln finding of fix round 3), and refuses too.
    for (tag, attr) in [
        ("gnu-aligned", "[[gnu::aligned(8)]]"),
        ("attribute", "__attribute__((aligned(8)))"),
        ("alignas", "alignas(8)"),
    ] {
        let name = format!("wc3-{tag}");
        let a = format!("namespace {attr} legacy {{\ninline int f() {{ return 1; }}\n}}\n");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], None);
        assert_eq!(
            lp.refusals[0],
            BTreeSet::from(["refuse(nested_opening) a.cpp:1:1 pin legacy::f()".to_owned()]),
            "{name}"
        );
        assert_eq!((&lp.end, post(&lp, "a.cpp")), (&End::Converged, a.clone()), "{name}");
        if tag != "alignas" {
            compile(&name, &lp.last.as_ref().unwrap().actual_post, None).unwrap();
        }
    }
    // An inline root and an inline nested destination: `inline namespace acme::v2`
    // is ill-formed whatever the destination is.
    let dep = "#pragma once\nnamespace acme {\ninline namespace v2 {}\n}\n";
    let a = "#include \"dep/acme.h\"\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let lp = probe("wc3-inline-dest", &multi(), "", &[("dep/acme.h", dep), ("a.cpp", a)], None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from([
            "refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()".to_owned(),
            "refuse(nested_opening) a.cpp:2:1 pin legacy::f()".to_owned()
        ])
    );
    assert_converged("wc3-inline-dest", &lp, None);
}

#[test]
fn wc3_a_keep_contests_the_other_observer_s_replace_at_the_name_token() {
    // `-DX` reads an inline root and a non-inline `acme` (`inline_mismatch`, local)
    // but no member, so it votes `keep`; the other observer renames. The keep is at
    // the name token, where the other's replace is, so the run does not rename the
    // opening under `-DX`'s feet (`inline namespace acme` after `namespace acme`).
    // From fix round 4 (OPEN-1) the `contested` refusal pins the replace's
    // subjects, and once `f` stays the opening keeps in both readings.
    let a = concat!(
        "#ifdef X\n#include \"dep/acme.h\"\n#define INL inline\n#else\n#define INL\n#endif\n",
        "INL namespace legacy {\n#ifndef X\ninline int f() { return 1; }\n#endif\n}\n",
    );
    let dep = "#pragma once\nnamespace acme { inline int x; }\n";
    let files = [("dep/acme.h", dep), ("a.cpp", a)];
    let orders: [&[(&str, &[&str])]; 2] =
        [&[("a.cpp", &["-DX"]), ("a.cpp", &[])], &[("a.cpp", &[]), ("a.cpp", &["-DX"])]];
    for (i, o) in orders.iter().enumerate() {
        let name = format!("wc3-keep-site-{i}");
        let lp = probe(&name, &rule(), "", &files, Some(o));
        let refused = ["refuse(contested) a.cpp:7:15 pin legacy::f()"];
        assert_refused_then_kept(&name, &lp, &refused, &files, Some(o));
    }
}

#[test]
fn sf_c1_an_inline_root_reopened_without_inline_refuses() {
    // The root is inline through a read-only dependency's declaration; the owned
    // reopening is written without `inline`. Renaming it would move `f` out of an
    // inline namespace (`u` finds it through `legacy` today).
    let dep = "#pragma once\ninline namespace legacy {\n}\n";
    let a = "#include \"dep/legacy.h\"\nnamespace legacy {\ninline int f() { return 1; }\n}\ninline int u() { return f(); }\n";
    let files = [("dep/legacy.h", dep), ("a.cpp", a)];
    let lp = pin_loop("sf-c1-dep", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()".to_owned()])
    );
    assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 2, a.to_owned()));
    compile_with("sf-c1-dep", &lp.last.as_ref().unwrap().actual_post, None, &[]).unwrap();

    // Declared inline only through a macro in the dependency.
    let dep = "#pragma once\n#define LEGACY_NS inline namespace legacy {}\nLEGACY_NS\n";
    let files = [("dep/legacy.h", dep), ("a.cpp", a)];
    let lp = pin_loop("sf-c1-dep-macro", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()".to_owned()])
    );
    assert_eq!((&lp.end, post(&lp, "a.cpp")), (&End::Converged, a.to_owned()));

    // h.h's inline opening is kept (all its members stay); a.cpp's plain reopening
    // would be renamed.
    let h = "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n";
    let a = "#include \"h.h\"\nnamespace legacy {\ninline int m() { return 1; }\n}\ninline int u() { return m() + s(); }\n";
    let files = [("h.h", h), ("a.cpp", a)];
    let lp = pin_loop("sf-c1-kept", &rule(), "stay legacy::s()\n", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin legacy::m()".to_owned()])
    );
    assert_eq!(
        (&lp.end, post(&lp, "a.cpp"), post(&lp, "h.h")),
        (&End::Converged, a.to_owned(), h.to_owned())
    );
    compile_with("sf-c1-kept", &lp.last.as_ref().unwrap().actual_post, None, &[]).unwrap();

    // Controls: an inline reopening, written directly or through a macro, renames.
    for (tag, open) in [("inline", "inline namespace legacy"), ("macro", "INL namespace legacy")] {
        let name = format!("sf-c1-ok-{tag}");
        let a = format!(
            "#define INL inline\ninline namespace legacy {{\ninline int s() {{ return 0; }}\n}}\n{open} {{\ninline int m() {{ return 1; }}\n}}\n"
        );
        let lp = probe(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_converged(&name, &lp, None);
        assert_eq!(lp.rounds, 1, "{name}");
    }
}

#[test]
fn sf_c2_destination_records_kill_the_surviving_mutants() {
    // C3: a destination made by a macro.
    let a = format!("#define MK(n) struct n {{}};\nMK(acme)\n{G}");
    let lp = probe("sf-c2-macro-made", &rule(), "", &[("a.cpp", &a)], None);
    assert_fold_refused("sf-c2-macro-made", &lp, "`acme` is a class");
    let dep = "#pragma once\n#define MK(n) struct n {};\nMK(acme)\n";
    let a = format!("#include \"dep/acme.h\"\n{G}");
    let lp =
        probe("sf-c2-macro-made-dep", &rule(), "", &[("dep/acme.h", dep), ("a.cpp", &a)], None);
    assert_fold_refused("sf-c2-macro-made-dep", &lp, "`acme` is a class");
    // C6: a using-declaration named like the destination.
    let a =
        format!("namespace other {{ inline int acme() {{ return 0; }} }}\nusing other::acme;\n{G}");
    let lp = probe("sf-c2-using", &rule(), "", &[("a.cpp", &a)], None);
    assert_fold_refused("sf-c2-using", &lp, "`acme` is a using-declaration");
    let a = format!("namespace other {{ struct acme {{}}; }}\nusing other::acme;\n{G}");
    let lp = probe("sf-c2-using-class", &rule(), "", &[("a.cpp", &a)], None);
    assert_fold_refused("sf-c2-using-class", &lp, "using-declaration");
}

#[test]
fn sf_c2_the_destination_extension_is_consulted_once_per_unit() {
    use slip_model::migrate::{BASIS_EXT_DESTINATION, consult_root_ext_key};
    let key = consult_root_ext_key(BASIS_EXT_DESTINATION);
    // Two openings that need rename: one consult.
    let src = format!("{G}namespace legacy {{\ninline int g() {{ return 2; }}\n}}\n");
    let plan = plan_observer("sf-c2-consult", &[("a.cpp", &src)], "a.cpp", |_| {}).unwrap();
    assert_eq!(plan.consulted.keys.iter().filter(|k| **k == key).count(), 1);
    // A unit with no opening that needs rename does not consult it.
    let plan = plan_observer(
        "sf-c2-no-consult",
        &[("a.cpp", "namespace other {\ninline int f() { return 1; }\n}\n")],
        "a.cpp",
        |_| {},
    )
    .unwrap();
    assert!(!plan.consulted.keys.contains(&key));
}

#[test]
fn wc3_a_local_nested_opening_the_basis_does_not_refuse_fails_closed() {
    // The basis loses the fold's `nested_opening` refusal: the plan must not rename
    // an inline root to a multi-component tail.
    let src = "inline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let err = plan_observer_with("wc3-fail-closed", &multi(), &[("a.cpp", src)], "a.cpp", |part| {
        part.blocks[0].refusals.clear();
    })
    .unwrap_err();
    assert!(err.contains("nested_opening") && err.contains("a.cpp:1:1"), "{err}");
    // A refusal of another kind at the opening is not the one: still a broken basis.
    let err = plan_observer_with(
        "wc3-fail-closed-other-kind",
        &multi(),
        &[("a.cpp", src)],
        "a.cpp",
        |part| {
            for r in &mut part.blocks[0].refusals {
                r.kind = BlockRefusalKind::IncludeSplit;
            }
        },
    )
    .unwrap_err();
    assert!(err.contains("nested_opening") && err.contains("a.cpp:1:1"), "{err}");
}

// ---------------------------------------------------------------------------
// WP-193 fix round 4: the destination and the renamed opening checked against
// every way a name can come to mean something else (`docs/wp/WP-193.md` "Fix
// round 4"): WD1 `to_ambiguous`, WD2 the opening that makes the root inline, WD3
// a header spelled through a macro, WD4 a pin set that cures, SF-D1 a pin that
// `stay` names, SF-D2 the surviving mutants.

fn rr(from: &str, to: &str) -> MigrateRule {
    MigrateRule::parse(from, to).unwrap()
}

/// The loop's image, compiled without `compile`'s `-Werror` (the pre-image of a
/// case whose root is reopened non-inline after an inline declaration warns).
fn image_compiles(name: &str, lp: &Loop, obs: Obs<'_>) {
    compile_with(name, &lp.last.as_ref().unwrap().actual_post, obs, &[]).unwrap();
}

/// Round 1 refuses `kind` once with `pins` at `site`, round 2 converges with
/// nothing edited (every listed file as written), and the image compiles.
fn assert_refused_then_kept(
    name: &str,
    lp: &Loop,
    kinds_sites_pins: &[&str],
    files: &[(&str, &str)],
    obs: Obs<'_>,
) {
    assert_eq!(
        lp.refusals[0],
        kinds_sites_pins.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<_>>(),
        "{name}"
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "{name}: {:?}", lp.refusals);
    for (f, text) in files {
        if !f.starts_with("dep/") {
            assert_eq!(post(lp, f), *text, "{name}: {f}");
        }
    }
    image_compiles(name, lp, obs);
}

const WD1_H: &str = "#pragma once\ninline namespace outer {\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n";

#[test]
fn wd1_a_to_under_an_inline_parent_collides_one_level_out() {
    let r = rr("outer::legacy", "outer::acme");
    let refused = ["refuse(to_ambiguous) h.h:3:1 pin legacy::f()"];
    // d1-inline-parent-sibling: a dependency's `::acme`, used by a read-only `u`.
    // Renamed, `acme::g()` in `u` would be ambiguous (`::acme`, `outer::acme`).
    let dep = "#pragma once\nnamespace acme {\ninline int g() { return 1; }\n}\n";
    let use_ = "#pragma once\ninline int u() { return acme::g(); }\n";
    let a = "#include \"dep/acme.h\"\n#include \"h.h\"\n#include \"dep/use.h\"\n";
    let files = [("dep/acme.h", dep), ("h.h", WD1_H), ("dep/use.h", use_), ("a.cpp", a)];
    let lp = pin_loop("wd1-sibling", &r, "", &files, None);
    assert_refused_then_kept("wd1-sibling", &lp, &refused, &files, None);
    // The class sibling.
    let dep = "#pragma once\nstruct acme { static int g() { return 1; } };\n";
    let files = [("dep/acme.h", dep), ("h.h", WD1_H), ("dep/use.h", use_), ("a.cpp", a)];
    let lp = pin_loop("wd1-class", &r, "", &files, None);
    assert_refused_then_kept("wd1-class", &lp, &refused, &files, None);
    // An owned use of `acme::g()`, the dependency included after the root.
    let dep = "#pragma once\nnamespace acme {\ninline int g() { return 1; }\n}\n";
    let a = "#include \"h.h\"\n#include \"dep/acme.h\"\ninline int u2() { return acme::g(); }\n";
    let files = [("dep/acme.h", dep), ("h.h", WD1_H), ("a.cpp", a)];
    let lp = pin_loop("wd1-owned-use", &r, "", &files, None);
    assert_refused_then_kept("wd1-owned-use", &lp, &refused, &files, None);
    // C++17: only a dependency makes `outer` inline (`namespace outer::legacy` reopens
    // it, which clang warns about).
    let depo = "#pragma once\ninline namespace outer {}\nnamespace acme {\ninline int g() { return 1; }\n}\n";
    let h = "#pragma once\nnamespace outer::legacy {\ninline int f() { return 2; }\n}\n";
    let a = "#include \"dep/o.h\"\n#include \"h.h\"\ninline int u2() { return acme::g(); }\n";
    let files = [("dep/o.h", depo), ("h.h", h), ("a.cpp", a)];
    let lp = pin_loop("wd1-c17", &r, "", &files, None);
    assert_refused_then_kept(
        "wd1-c17",
        &lp,
        &["refuse(to_ambiguous) h.h:2:1 pin legacy::f()"],
        &files,
        None,
    );
    // Two inline levels: the new name is visible two scopes out, and one.
    let r2 = rr("o1::o2::legacy", "o1::o2::acme");
    let h2 = "#pragma once\ninline namespace o1 {\ninline namespace o2 {\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n}\n";
    let a = "#include \"dep/x.h\"\n#include \"h.h\"\n";
    for (tag, dep) in [
        ("global", "#pragma once\nnamespace acme { inline int g() { return 1; } }\n"),
        ("middle", "#pragma once\ninline namespace o1 { inline int acme() { return 1; } }\n"),
    ] {
        let name = format!("wd1-two-levels-{tag}");
        let files = [("dep/x.h", dep), ("h.h", h2), ("a.cpp", a)];
        let lp = pin_loop(&name, &r2, "", &files, None);
        assert_refused_then_kept(
            &name,
            &lp,
            &["refuse(to_ambiguous) h.h:4:1 pin legacy::f()"],
            &files,
            None,
        );
    }
    // Controls: nothing named `acme` where the new name is visible.
    let lp = pin_loop(
        "wd1-two-levels-none",
        &r2,
        "",
        &[("dep/x.h", "#pragma once\n"), ("h.h", h2), ("a.cpp", a)],
        None,
    );
    assert_converged("wd1-two-levels-none", &lp, None);
    assert!(post(&lp, "h.h").contains("namespace acme {\ninline int f()"));
}

#[test]
#[allow(clippy::too_many_lines, reason = "one table of WD1 variants, each a few lines")]
fn wd1_variants_collisions_directives_and_hiding() {
    let r = rr("outer::legacy", "outer::acme");
    let refused = ["refuse(to_ambiguous) h.h:3:1 pin legacy::f()"];
    let a = "#include \"dep/x.h\"\n#include \"h.h\"\n";
    // Every kind of entity one level out (`what` is in the fold's note).
    for (tag, dep) in [
        (
            "using-decl",
            "#pragma once\nnamespace other { inline int acme() { return 1; } }\nusing other::acme;\n",
        ),
        ("class-template", "#pragma once\ntemplate <class T> struct acme {};\n"),
        ("fn-template", "#pragma once\ntemplate <class T> int acme(T) { return 1; }\n"),
        ("enumerator", "#pragma once\nenum E { acme };\n"),
        ("typedef", "#pragma once\ntypedef int acme;\n"),
        ("c-typedef", "#pragma once\nextern \"C\" {\ntypedef struct acme { int v; } acme;\n}\n"),
        ("c-function", "#pragma once\nextern \"C\" { int acme(void); }\n"),
        ("variable", "#pragma once\nextern int acme;\n"),
        ("namespace-alias", "#pragma once\nnamespace q {}\nnamespace acme = q;\n"),
        ("concept", "#pragma once\ntemplate <class T> concept acme = true;\n"),
    ] {
        let name = format!("wd1-v-{tag}");
        let files = [("dep/x.h", dep), ("h.h", WD1_H), ("a.cpp", a)];
        let lp = pin_loop(&name, &r, "", &files, None);
        assert_refused_then_kept(&name, &lp, &refused, &files, None);
    }
    // Names that the new namespace neither meets nor hides: renamed.
    for (tag, dep) in [
        ("none", "#pragma once\n"),
        ("scoped-enumerator", "#pragma once\nenum class E { acme };\n"),
        ("member-of-another-namespace", "#pragma once\nnamespace z { int acme(); }\n"),
    ] {
        let name = format!("wd1-ok-{tag}");
        let lp = pin_loop(&name, &r, "", &[("dep/x.h", dep), ("h.h", WD1_H), ("a.cpp", a)], None);
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "h.h").contains("namespace acme {\ninline int f()"), "{name}");
    }
    // The destination already declared there: the rename extends it.
    let hd = "#pragma once\ninline namespace outer {\nnamespace acme { inline int k() { return 3; } }\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n";
    let lp = pin_loop(
        "wd1-ok-declared",
        &r,
        "",
        &[("dep/x.h", "#pragma once\n"), ("h.h", hd), ("a.cpp", a)],
        None,
    );
    assert_converged("wd1-ok-declared", &lp, None);
    // `using namespace outer;` at file scope exposes `outer::acme` to the global
    // scope, in the owned header or in a dependency included after it.
    let dep = "#pragma once\nnamespace acme { inline int g() { return 1; } }\n";
    let plain =
        "#pragma once\nnamespace outer {\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n";
    let h = format!("{plain}using namespace outer;\n");
    let files = [("dep/x.h", dep), ("h.h", h.as_str()), ("a.cpp", a)];
    let lp = pin_loop("wd1-directive", &r, "", &files, None);
    assert_refused_then_kept(
        "wd1-directive",
        &lp,
        &["refuse(to_ambiguous) h.h:3:1 pin outer::legacy::f()"],
        &files,
        None,
    );
    let dep2 = "#pragma once\nnamespace acme { inline int g() { return 1; } }\nusing namespace outer;\ninline int u() { return acme::g(); }\n";
    let files =
        [("dep/x.h", dep2), ("h.h", plain), ("a.cpp", "#include \"h.h\"\n#include \"dep/x.h\"\n")];
    let lp = pin_loop("wd1-directive-dep", &r, "", &files, None);
    assert_refused_then_kept(
        "wd1-directive-dep",
        &lp,
        &["refuse(to_ambiguous) h.h:3:1 pin outer::legacy::f()"],
        &files,
        None,
    );
    let lp = pin_loop(
        "wd1-ok-directive",
        &r,
        "",
        &[("dep/x.h", "#pragma once\n"), ("h.h", h.as_str()), ("a.cpp", a)],
        None,
    );
    assert_converged("wd1-ok-directive", &lp, None);
    // Hiding: inside a non-inline `outer`, the new `outer::acme` hides `::acme`.
    let hh = "#pragma once\nnamespace outer {\nnamespace legacy {\ninline int f() { return 2; }\n}\ninline int u() { return acme::g(); }\n}\n";
    let files = [("dep/x.h", dep), ("h.h", hh), ("a.cpp", a)];
    let lp = pin_loop("wd1-hide", &r, "", &files, None);
    assert_refused_then_kept(
        "wd1-hide",
        &lp,
        &["refuse(to_ambiguous) h.h:3:1 pin outer::legacy::f()"],
        &files,
        None,
    );
    // An inline grandparent over a non-inline parent: `o1::mid::acme` is not
    // visible in `o1`, but it hides `o1::acme` and `::acme` inside `mid`.
    let rg = rr("o1::mid::legacy", "o1::mid::acme");
    let hg = "#pragma once\ninline namespace o1 {\nnamespace mid {\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n}\n";
    let dep_fn = "#pragma once\ninline namespace o1 { inline int acme() { return 1; } }\n";
    let files = [("dep/x.h", dep_fn), ("h.h", hg), ("a.cpp", a)];
    let lp = pin_loop("wd1-grandparent", &rg, "", &files, None);
    assert_refused_then_kept(
        "wd1-grandparent",
        &lp,
        &["refuse(to_ambiguous) h.h:4:1 pin mid::legacy::f()"],
        &files,
        None,
    );
    // `--to` names an inline sibling of the root: the destination is inline and the
    // root is not (`inline_mismatch`, WB1).
    let hs = "#pragma once\nnamespace outer {\ninline namespace acme { inline int g() { return 1; } }\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n";
    let files = [("h.h", hs), ("a.cpp", "#include \"h.h\"\n")];
    let lp = pin_loop("wd1-inline-sibling", &r, "", &files, None);
    assert_refused_then_kept(
        "wd1-inline-sibling",
        &lp,
        &["refuse(inline_mismatch) h.h:4:1 pin outer::legacy::f()"],
        &files,
        None,
    );
    // A root inside an unnamed namespace is not `--from`'s (`path_with_anon`).
    let ha = "namespace outer {\nnamespace {\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n}\nnamespace acme { inline int g() { return 1; } }\n";
    let lp = pin_loop("wd1-anon-parent", &r, "", &[("a.cpp", ha)], None);
    assert_eq!((&lp.end, post(&lp, "a.cpp")), (&End::Converged, ha.to_owned()));
}

/// Every `(first, second)` order of two flag sets on `a.cpp`.
fn both_orders<'a>(x: &'a [&'a str], y: &'a [&'a str]) -> [[(&'a str, &'a [&'a str]); 2]; 2] {
    [[("a.cpp", x), ("a.cpp", y)], [("a.cpp", y), ("a.cpp", x)]]
}

#[test]
fn wd2_renaming_the_opening_that_makes_the_root_inline_refuses() {
    // `h.h` opens `legacy` inline; `k.h` reopens it without `inline` and a
    // read-only `u` names its stayer `b()` unqualified, through the inline root.
    let h = "#pragma once\ninline namespace legacy {\ninline int a() { return 1; }\n}\n";
    let k = "#pragma once\nnamespace legacy {\ninline int b() { return 2; }\n}\n";
    let use_ = "#pragma once\ninline int u() { return b(); }\n";
    let m = "#include \"h.h\"\n#include \"k.h\"\n#include \"dep/use.h\"\n";
    // Deviation 4's route: both openings refuse, each pins its own movers
    // (with WP-195 R1 also refusing read-only `dep/use.h`'s call to moving `b()`).
    let files = [("h.h", h), ("k.h", k), ("dep/use.h", use_), ("a.cpp", m)];
    let lp = pin_loop("wd2-renamed-away", &rule(), "", &files, None);
    assert_refused_then_kept(
        "wd2-renamed-away",
        &lp,
        &[
            "refuse(inline_mismatch) h.h:2:1 pin legacy::a()",
            "refuse(inline_mismatch) k.h:2:1 pin legacy::b()",
            "refuse(not_owned) dep/use.h:2:25 pin legacy::b()",
        ],
        &files,
        None,
    );
    // The stay route: `b()` stays, so the inline opening must too.
    let lp = pin_loop("wd2-renamed-away-stay", &rule(), "stay legacy::b()\n", &files, None);
    assert_refused_then_kept(
        "wd2-renamed-away-stay",
        &lp,
        &["refuse(inline_mismatch) h.h:2:1 pin legacy::a()"],
        &files,
        None,
    );
    // Only one translation unit sees the inline opening.
    let files = [
        ("h.h", h),
        ("k.h", k),
        ("a.cpp", m),
        ("dep/use.h", use_),
        ("b.cpp", "#include \"k.h\"\n"),
    ];
    let lp = pin_loop("wd2-one-tu", &rule(), "", &files, None);
    assert_refused_then_kept(
        "wd2-one-tu",
        &lp,
        &[
            "refuse(inline_mismatch) h.h:2:1 pin legacy::a()",
            "refuse(inline_mismatch) k.h:2:1 pin legacy::b()",
            "refuse(not_owned) dep/use.h:2:25 pin legacy::b()",
        ],
        &files,
        None,
    );
    // Both openings in one file.
    let a = "inline namespace legacy {\ninline int a() { return 1; }\n}\nnamespace legacy {\ninline int b() { return 2; }\n}\n#include \"dep/use.h\"\n";
    let files = [("dep/use.h", use_), ("a.cpp", a)];
    let lp = pin_loop("wd2-dev4-same-file", &rule(), "", &files, None);
    assert_refused_then_kept(
        "wd2-dev4-same-file",
        &lp,
        &[
            "refuse(inline_mismatch) a.cpp:1:1 pin legacy::a()",
            "refuse(inline_mismatch) a.cpp:4:1 pin legacy::b()",
            "refuse(not_owned) dep/use.h:2:25 pin legacy::b()",
        ],
        &files,
        None,
    );
    // Control: the staying reopening is written `inline` too, so the inline opening
    // renames and the stayer keeps its inline namespace.
    let k2 = "#pragma once\ninline namespace legacy {\ninline int b() { return 2; }\n}\n";
    let files = [("h.h", h), ("k.h", k2), ("dep/use.h", use_), ("a.cpp", m)];
    let lp = pin_loop("wd2-both-inline", &rule(), "stay legacy::b()\n", &files, None);
    assert_converged("wd2-both-inline", &lp, None);
    assert_eq!(lp.rounds, 1);
    assert!(post(&lp, "h.h").contains("inline namespace acme {"), "{}", post(&lp, "h.h"));
    assert_eq!(post(&lp, "k.h"), k2);
}

#[test]
fn wd3_any_macro_in_the_opening_s_header_forbids_the_multi_component_tail() {
    let attrs = [
        ("dep", "[[deprecated]]"),
        ("vis", "[[gnu::visibility(\"default\")]]"),
        ("gnuattr", "__attribute__((visibility(\"default\")))"),
        ("abi", "[[gnu::abi_tag(\"x\")]]"),
        ("empty", "[[]]"),
        ("using", "[[using gnu: visibility(\"default\")]]"),
        ("unknown", "[[vendor::thing]]"),
    ];
    let f_once = BTreeSet::from(["stay legacy::f()\n".to_owned()]);
    for (t, at) in attrs {
        // Written directly, and through a macro every observer defines.
        for (shape, pre, site) in [
            ("direct", String::new(), "a.cpp:1:1"),
            ("macro-all", format!("#define ATTR {at}\n"), "a.cpp:2:1"),
        ] {
            let name = format!("wd3-{shape}-{t}");
            let open = if shape == "direct" { at } else { "ATTR" };
            let a =
                format!("{pre}namespace {open} legacy {{\ninline int f() {{ return 1; }}\n}}\n");
            let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], None);
            let refused = format!("refuse(nested_opening) {site} pin legacy::f()");
            assert_refused_then_kept(&name, &lp, &[refused.as_str()], &[("a.cpp", &a)], None);
            assert!(f_once.contains(&lp.policy), "{name}: {}", lp.policy);
        }
        let cond = format!("#ifdef X\n#define ATTR {at}\n#else\n#define ATTR\n#endif\n");
        for (i, obs) in both_orders(&["-DX"], &[]).iter().enumerate() {
            // One observer's macro spells the attribute (`d3-macro-one-*`).
            let name = format!("wd3-macro-one-{t}-o{i}");
            let a = format!("{cond}namespace ATTR legacy {{\ninline int f() {{ return 1; }}\n}}\n");
            let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], Some(obs));
            let refused = ["refuse(nested_opening) a.cpp:6:1 pin legacy::f()"];
            assert_refused_then_kept(&name, &lp, &refused, &[("a.cpp", &a)], Some(obs));
            // The member only in the plain reading (`d3-attr-*`).
            let name = format!("wd3-attr-{t}-o{i}");
            let a = format!(
                "{cond}namespace ATTR legacy {{\n#ifndef X\ninline int f() {{ return 1; }}\n#endif\n}}\n"
            );
            let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], Some(obs));
            assert_refused_then_kept(&name, &lp, &refused, &[("a.cpp", &a)], Some(obs));
            // Members in both readings (`d3-attr-local-*`).
            let name = format!("wd3-attr-local-{t}-o{i}");
            let a = format!(
                "{cond}namespace ATTR legacy {{\ninline int k() {{ return 1; }}\n#ifndef X\ninline int m() {{ return 2; }}\n#endif\n}}\n"
            );
            let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], Some(obs));
            let refused = ["refuse(nested_opening) a.cpp:6:1 pin legacy::k(), legacy::m()"];
            assert_refused_then_kept(&name, &lp, &refused, &[("a.cpp", &a)], Some(obs));
        }
    }
}

#[test]
fn wd3_variants_pragma_function_like_and_empty_macros() {
    for (t, pre, hdr, site, pin) in [
        (
            "pragma",
            "",
            "namespace _Pragma(\"GCC diagnostic ignored \\\"-Wunused\\\"\") legacy {",
            "a.cpp:1:1",
            "legacy::f()",
        ),
        (
            "fn-macro-attr",
            "#define VIS(x) __attribute__((visibility(x)))\n",
            "namespace VIS(\"default\") legacy {",
            "a.cpp:2:1",
            "legacy::f()",
        ),
        (
            "empty-macro",
            "#define NOTHING\n",
            "namespace NOTHING legacy {",
            "a.cpp:2:1",
            "legacy::f()",
        ),
        (
            "empty-fn-macro",
            "#define NOTHING()\n",
            "namespace NOTHING() legacy {",
            "a.cpp:2:1",
            "legacy::f()",
        ),
        (
            "nested-form",
            "#define NOTHING\n",
            "namespace NOTHING legacy::inner {",
            "a.cpp:2:1",
            "legacy::inner::f()",
        ),
    ] {
        let name = format!("wd3-v-{t}");
        let a = format!("{pre}{hdr}\ninline int f() {{ return 1; }}\n}}\n");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], None);
        let refused = format!("refuse(nested_opening) {site} pin {pin}");
        assert_refused_then_kept(&name, &lp, &[refused.as_str()], &[("a.cpp", &a)], None);
    }
    // Controls: a comment is not a token, and the plain header.
    for (t, hdr) in [("comment", "namespace /* [[x]] */ legacy {"), ("plain", "namespace legacy {")]
    {
        let name = format!("wd3-ok-{t}");
        let a = format!("{hdr}\ninline int f() {{ return 1; }}\n}}\n");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], None);
        assert_converged(&name, &lp, None);
        assert_eq!(lp.rounds, 1, "{name}");
        assert!(post(&lp, "a.cpp").contains(" acme::v2 {"), "{name}: {}", post(&lp, "a.cpp"));
    }
}

const INL: &str = "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n";

#[test]
fn wd4_readings_of_one_opening_share_its_close_brace_and_its_pins() {
    // Members only in the plain reading: the inline reading's block has none, and
    // the refusal pins the plain reading's member.
    let a = format!(
        "{INL}INL namespace legacy {{\n#ifndef X\ninline int m() {{ return 2; }}\n#endif\n}}\n"
    );
    for (i, obs) in both_orders(&["-DX"], &[]).iter().enumerate() {
        let name = format!("wd4-inl-only-plain-o{i}");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], Some(obs));
        assert_refused_then_kept(
            &name,
            &lp,
            &["refuse(nested_opening) a.cpp:6:5 pin legacy::m()"],
            &[("a.cpp", &a)],
            Some(obs),
        );
    }
    // The same in a header read by two translation units, one each way.
    let h = format!(
        "#pragma once\n{INL}INL namespace legacy {{\n#ifndef X\ninline int m() {{ return 2; }}\n#endif\n}}\n"
    );
    let files =
        [("h.h", h.as_str()), ("a.cpp", "#include \"h.h\"\n"), ("b.cpp", "#include \"h.h\"\n")];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("b.cpp", &[])];
    let lp = pin_loop("wd4-inl-two-tus", &multi(), "", &files, Some(obs));
    assert_refused_then_kept(
        "wd4-inl-two-tus",
        &lp,
        &["refuse(nested_opening) h.h:7:5 pin legacy::m()"],
        &files,
        Some(obs),
    );
    // Three readings of one opening (two stacked macros), in every observer order.
    let a = "#ifdef X\n#define I1 inline\n#else\n#define I1\n#endif\n#ifdef Y\n#define I2 inline\n#else\n#define I2\n#endif\nI1 I2 namespace legacy {\ninline int k() { return 1; }\n#ifndef X\ninline int m() { return 2; }\n#endif\n#ifndef Y\ninline int n() { return 3; }\n#endif\n}\n";
    let flags: [&[&str]; 3] = [&["-DX"], &["-DY"], &[]];
    for (i, order) in
        [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]].iter().enumerate()
    {
        let name = format!("wd4-inl-stack-o{i}");
        let obs: Vec<(&str, &[&str])> = order.iter().map(|&j| ("a.cpp", flags[j])).collect();
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", a)], Some(&obs));
        assert_refused_then_kept(
            &name,
            &lp,
            &[
                "refuse(nested_opening) a.cpp:11:1 pin legacy::k(), legacy::n()",
                "refuse(nested_opening) a.cpp:11:4 pin legacy::k(), legacy::m()",
                "refuse(nested_opening) a.cpp:11:7 pin legacy::k(), legacy::m(), legacy::n()",
            ],
            &[("a.cpp", a)],
            Some(&obs),
        );
    }
}

/// The fixtures whose run renders a refusal with `pin none`, each with the reason
/// no stay set cures it (WD4's invariant). A `pin none` line absent from this
/// table fails [`wd4_every_empty_pin_set_names_why_no_stay_cures_it`].
///
/// WP-195 FR2 (ruling 9) judges `Lookup::Adl` from Kiln's associated set, and
/// every refusal it gives pins the movers that cure it: FR1's interim `pin none`
/// entries are gone.
///
/// WP-195 FR3 (SF-C3): a name with no spelled range (here a friend declarator-id
/// outside the main file: Kiln gives no `editable_file_range`, FR2's request 4)
/// has no identifier for the capture test; where the free reading keeps and the
/// captured one does not, no stay decides it (Q4, WP-3696, answers it).
///
/// WP-195 FR4 (N-D2 guard): an all-stayer block with a skipped conditional
/// group is `Mixed` (`09` §5.2) and renamed whole until WP-194's wraps have a
/// CLI caller; it has no mover to pin, and staying everything leaves it
/// mixed. Removed with the guard (ledger row 96).
const UNCURABLE: &[(&str, &str, &str)] = &[
    (
        "friend-first-declaration-refused",
        "refuse(crossing) box.h:5:24 pin none",
        "SF-C3: the friend declarator-id in a header has no spelled range; capture is Q4's",
    ),
    (
        "move-all-stayers-with-skipped-group-before",
        "refuse(unsupported_role) a.cpp:7:15 pin none",
        "N-D2: a skipped group makes the all-stayer block mixed; renamed until WP-194's wraps",
    ),
    (
        "move-all-stayers-with-skipped-group-after",
        "refuse(unsupported_role) a.cpp:7:15 pin none",
        "N-D2: a skipped group makes the all-stayer block mixed; renamed until WP-194's wraps",
    ),
];

#[test]
fn wd4_every_empty_pin_set_names_why_no_stay_cures_it() {
    let dir = common::migrate_driver::migrate_fixtures_dir();
    let entries = common::migrate_driver::parse_index(&dir.join("INDEX.md")).unwrap();
    let mut seen = Vec::new();
    let mut unexplained = Vec::new();
    for e in &entries {
        let case = dir.join(&e.case);
        if !case.is_dir() {
            continue;
        }
        let Ok(res) = common::migrate_driver::run_case(&case) else { continue };
        for line in res.rendered_refusals.iter().filter(|l| l.ends_with(" pin none")) {
            seen.push(e.case.clone());
            match UNCURABLE.iter().find(|(c, l, _)| *c == e.case && line.starts_with(l)) {
                Some((_, _, why)) => assert!(!why.is_empty()),
                None => unexplained.push(format!("{}: {line}", e.case)),
            }
            // No stay set cures it: not even every unit under `--from` staying.
            let all = common::migrate_driver::run_case_staying_everything(&case).unwrap();
            assert!(
                all.fold_error.is_some() || !all.rendered_refusals.is_empty(),
                "{}: `{line}` is cured by staying everything",
                e.case
            );
        }
    }
    assert!(unexplained.is_empty(), "pin none without a reason: {unexplained:#?}");
    for (c, _, _) in UNCURABLE {
        assert!(seen.iter().any(|s| s == c), "{c}: no longer renders pin none; drop it");
    }
}

/// Every kind of unit a namespace block can hold, and the pins it renders as
/// (`None`: no unit key, so the block has no mover and is kept with nothing
/// refused).
const UNITS: &[(&str, &str, Option<&str>)] = &[
    ("fn", "inline int f0() { return 1; }\n", Some("legacy::f0()")),
    ("var", "inline int v0 = 1;\n", Some("legacy::v0")),
    ("class", "struct S0 {};\n", Some("legacy::S0")),
    ("fwd", "struct S1;\n", Some("legacy::S1")),
    ("enum", "enum E0 { e0 };\n", Some("legacy::E0")),
    ("enum-class", "enum class E1 { a };\n", Some("legacy::E1")),
    ("typedef", "typedef int T0;\n", Some("legacy::T0")),
    ("using-alias", "using U0 = int;\n", Some("legacy::U0")),
    ("class-template", "template <class T> struct TS0 {};\n", Some("legacy::TS0")),
    ("alias-template", "template <class T> using TA0 = T;\n", Some("legacy::TA0")),
    ("fn-template", "template <class T> int tf0(T) { return 0; }\n", Some("legacy::tf0")),
    ("var-template", "template <class T> constexpr int tv0 = 0;\n", Some("legacy::tv0")),
    ("concept", "template <class T> concept C0 = true;\n", Some("legacy::C0")),
    ("namespace-alias", "namespace L0 = ::dep_ns;\n", Some("legacy::L0")),
    ("namespace-alias-self", "namespace L1 = ::legacy;\n", Some("legacy::L1")),
    ("using-decl", "using ::dep_ns::g;\n", Some("legacy::g")),
    ("using-enum", "using enum dep_ns::DE;\n", None),
    ("static-fn", "static int sf0() { return 0; }\n", Some("legacy::sf0()")),
    ("extern-c", "extern \"C\" { inline int cf0() { return 0; } }\n", Some("legacy::cf0()")),
    (
        "specialization",
        "template <class T> int ts1(T) { return 0; }\ntemplate <> inline int ts1<int>(int) { return 1; }\n",
        Some("legacy::ts1, legacy::ts1<int>(int)"),
    ),
    (
        "deduction-guide",
        "template <class T> struct DG { DG(T) {} };\nDG(int) -> DG<long>;\n",
        Some("legacy::DG, legacy::<deduction guide for DG>"),
    ),
    ("block-extern-only", "inline int bf0() { extern int bx0; return bx0; }\n", None),
    ("static-var", "static int sv0 = 0;\n", Some("legacy::sv0")),
    ("const-var", "const int cv0 = 0;\n", Some("legacy::cv0")),
];

/// The dependency [`UNITS`] name.
const UNITS_DEP: &str = "#pragma once\nnamespace dep_ns { inline int g() { return 0; } enum DE { d0 }; }\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n";

#[test]
fn sf_d1_every_rendered_pin_parses_back_as_a_stay_the_resolver_accepts() {
    // Two refusals that pin a block's movers: `nested_opening` (an inline root under
    // a multi-component `--to`) and `macro_body` (an opening spelled by a macro).
    // Round 2 stays every pin; a stay that names nothing fails the fold
    // (`PolicyNamesNothing`), so convergence with the block as written is the
    // round trip: rendered, parsed, resolved, and the unit kept.
    let dep = UNITS_DEP;
    for (t, u, pins) in UNITS {
        for (shape, r, open, close, kind) in [
            ("inline", multi(), "inline namespace legacy {\n", "}\n", "nested_opening"),
            ("macro", rule(), "DEP_BEGIN_NS\n", "DEP_END_NS\n", "macro_body"),
        ] {
            let name = format!("sf-d1-{shape}-{t}");
            let a = format!("#include \"dep/d.h\"\n{open}{u}{close}");
            let files = [("dep/d.h", dep), ("a.cpp", a.as_str())];
            let lp = pin_loop(&name, &r, "", &files, None);
            if let Some(p) = pins {
                let refused = format!("refuse({kind}) a.cpp:2:1 pin {p}");
                // WP-195 FR2 ruling 1: the alias target `::legacy` is evaluated;
                // under `--to acme::v2` it no longer names the alias's target
                // once the alias moves, so it is refused too, by the same pin.
                let target = format!("refuse(unsupported_role) a.cpp:3:16 pin {p}");
                let mut want = vec![refused.as_str()];
                // Fix round 4 (M4-R4 guard): under `--to acme` too, the
                // alias's `::legacy` names nothing once the block moves
                // (`dangling_target`), by the same pin.
                if *t == "namespace-alias-self" {
                    want.push(target.as_str());
                }
                assert_refused_then_kept(&name, &lp, &want, &files, None);
            } else {
                assert_converged(&name, &lp, None);
                assert_eq!((lp.rounds, post(&lp, "a.cpp")), (1, a.clone()), "{name}");
            }
        }
    }
    // Units whose display differs between an inline root (members show without it)
    // and a plain one: the pin is what that observer's `policy_name` gives, and it
    // resolves.
    for (t, u, inline_pins, macro_pins) in [
        (
            "friend",
            "struct FR { friend int ff0(FR) { return 0; } };\n",
            "legacy::FR, legacy::ff0(FR)",
            "legacy::FR, legacy::ff0(legacy::FR)",
        ),
        (
            "nested",
            "namespace sub { inline int g0() { return 0; } }\n",
            "sub::g0()",
            "legacy::sub::g0()",
        ),
        (
            "anonymous",
            "namespace { inline int an0() { return 0; } }\n",
            "legacy::(anonymous)::(anonymous namespace)::an0()",
            "legacy::(anonymous namespace)::an0()",
        ),
    ] {
        for (shape, r, open, close, kind, p) in [
            (
                "inline",
                multi(),
                "inline namespace legacy {\n",
                "}\n",
                "nested_opening",
                inline_pins,
            ),
            ("macro", rule(), "DEP_BEGIN_NS\n", "DEP_END_NS\n", "macro_body", macro_pins),
        ] {
            let name = format!("sf-d1-{shape}-{t}");
            let a = format!("#include \"dep/d.h\"\n{open}{u}{close}");
            let files = [("dep/d.h", dep), ("a.cpp", a.as_str())];
            let lp = pin_loop(&name, &r, "", &files, None);
            let refused = format!("refuse({kind}) a.cpp:2:1 pin {p}");
            assert_refused_then_kept(&name, &lp, &[refused.as_str()], &files, None);
        }
    }
}

#[test]
fn sf_d1_an_alias_holder_in_another_header_converges() {
    // `d6-alias-other-header`: 175 ties the alias `L` (a holder of `rf`'s closure) to
    // `caller()`; the pin names `legacy::L`, which `stay` resolves.
    let rf = "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";
    let x = format!("#pragma once\nnamespace legacy {{\n{rf}}}\n");
    let a = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace L = ::legacy;\nstruct P { int v = 1; };\n}\n";
    let c = "#include \"a.h\"\nnamespace legacy {\nint caller() { return L::rf(0); }\nint other() { return P{}.v; }\n}\n";
    let files = [("x.h", x.as_str()), ("a.h", a), ("c.cpp", c)];
    // Once both stay, their blocks are mixed (N-D2). WP-195 FR4: round 1 also
    // refuses the alias's target `::legacy`, which would name nothing once its
    // block moves (M4-R4 guard, `dangling_target`), pinning `L` and the block's
    // mover `P`. Round 2: `c.cpp`'s block is still mixed, and the stayed
    // `caller()` would be renamed with it (`acme`, where `L` is not found)
    // until WP-194's wraps, so its row refuses `stay_not_honoured` (N-D2 guard)
    // pinning `other()`. Round 3 converges with every unit staying: nothing
    // is renamed, and the image compiles (before FR4 the converged image did
    // not: `use of undeclared identifier 'L'`).
    let lp = pin_loop("sf-d1-alias-other-header", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from([
            "refuse(unkeyed_unit) x.h:2:1 pin legacy::L, legacy::caller()".to_owned(),
            "refuse(unsupported_role) a.h:4:15 pin legacy::L, legacy::P".to_owned(),
        ])
    );
    assert_eq!(
        lp.refusals[1],
        BTreeSet::from(["refuse(unsupported_role) c.cpp:3:23 pin legacy::other()".to_owned()])
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 3), "{:?}", lp.refusals);
    assert_eq!(
        lp.policy,
        "stay legacy::L\nstay legacy::P\nstay legacy::caller()\nstay legacy::other()\n"
    );
    for (f, text) in files {
        assert_eq!(post(&lp, f), text, "{f}");
    }
    image_compiles("sf-d1-alias-other-header", &lp, None);
}

#[test]
fn sf_d1_a_block_holding_only_a_using_declaration_or_an_alias_pins_it() {
    // The map's movers are the fold's: a using-declaration, a namespace alias and a
    // C-linkage function are units with keys, so an SF-C1 opening holding only one
    // refuses with it as the pin (not a `keep` the fold's plan does not know), and
    // a second opening's refusal pins its own.
    let dep = "#pragma once\nnamespace dep_ns { inline int g() { return 0; } }\ninline namespace legacy {}\n";
    for (t, u, pin) in [
        ("using", "using ::dep_ns::g;\n", "legacy::g"),
        ("alias", "namespace L0 = ::dep_ns;\n", "legacy::L0"),
        ("extern-c", "extern \"C\" { inline int cf0() { return 0; } }\n", "legacy::cf0()"),
    ] {
        let name = format!("sf-d1-only-{t}");
        let a = format!("#include \"dep/d.h\"\nnamespace legacy {{\n{u}}}\n");
        let files = [("dep/d.h", dep), ("a.cpp", a.as_str())];
        let lp = pin_loop(&name, &rule(), "", &files, None);
        let refused = format!("refuse(inline_mismatch) a.cpp:2:1 pin {pin}");
        assert_refused_then_kept(&name, &lp, &[refused.as_str()], &files, None);
        let name = format!("sf-d1-only-{t}-and-inline");
        let a = format!(
            "#include \"dep/d.h\"\nnamespace legacy {{\n{u}}}\ninline namespace legacy {{\ninline int k() {{ return 1; }}\n}}\n"
        );
        let files = [("dep/d.h", dep), ("a.cpp", a.as_str())];
        let lp = pin_loop(&name, &rule(), "", &files, None);
        let first = format!("refuse(inline_mismatch) a.cpp:2:1 pin {pin}");
        assert_refused_then_kept(
            &name,
            &lp,
            &[first.as_str(), "refuse(inline_mismatch) a.cpp:5:1 pin legacy::k()"],
            &files,
            None,
        );
    }
}

// SF-D2: the mutants re-check d found alive (D1, D2, D3, D5, D6).

#[test]
fn sf_d2_macros_a_target_or_a_forced_include_defines_refuse_the_rule() {
    // D1: `linux` is predefined under `-std=gnu++20`.
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-std=gnu++20"])];
    let lp = pin_loop("sf-d2-predefined", &rr("legacy", "linux"), "", &[("a.cpp", G)], Some(obs));
    assert_to_is_macro("sf-d2-predefined", &lp, "linux");
    // D2: `-include cfg.h` defines it before the main file.
    let cfg = "#define acme acme_v2\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-include", "cfg.h"])];
    let lp =
        pin_loop("sf-d2-forced-include", &rule(), "", &[("cfg.h", cfg), ("a.cpp", G)], Some(obs));
    assert_to_is_macro("sf-d2-forced-include", &lp, "acme");
    // D6: pushed while undefined, defined, the opening, then popped: live at the
    // opening.
    let a = format!(
        "_Pragma(\"push_macro(\\\"acme\\\")\")\n#define acme 1\n{G}_Pragma(\"pop_macro(\\\"acme\\\")\")\n"
    );
    let lp = pin_loop("sf-d2-push-define-pop", &rule(), "", &[("a.cpp", &a)], None);
    assert_to_is_macro("sf-d2-push-define-pop", &lp, "acme");
}

#[test]
fn sf_d2_block_scope_declarations_in_a_constructor_and_a_destructor() {
    // D3.
    for (tag, decl, what) in [
        ("ctor", "struct S { S() { extern int acme; } };\n", "`acme` is a block-scope variable"),
        ("dtor", "struct S { ~S() { void acme(); } };\n", "`acme` is a block-scope function"),
    ] {
        let name = format!("sf-d2-{tag}");
        let a = format!("{decl}{G}");
        let lp = pin_loop(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_fold_refused(&name, &lp, what);
    }
}

#[test]
fn sf_d2_the_cxx20_inline_form_of_the_root_refuses() {
    // D5: `namespace outer::inline legacy {}` in a dependency makes the root inline.
    let dep = "#pragma once\nnamespace outer::inline legacy {}\n";
    let a = "#include \"dep/legacy.h\"\nnamespace outer::legacy {\ninline int f() { return 1; }\n}\ninline int u() { return outer::f(); }\n";
    let files = [("dep/legacy.h", dep), ("a.cpp", a)];
    let lp =
        pin_loop("sf-d2-c20-inline-root", &rr("outer::legacy", "outer::acme"), "", &files, None);
    assert_refused_then_kept(
        "sf-d2-c20-inline-root",
        &lp,
        &["refuse(inline_mismatch) a.cpp:2:1 pin outer::f()"],
        &files,
        None,
    );
}

// ---------------------------------------------------------------------------
// Fix round 4, second part: OPEN-1 (a `contested` refusal pins the subjects of the
// replace it rejects) and OPEN-2 (a skipped group another reading read).

/// `-DX` includes a dependency's `inline namespace legacy {}`: it reads the root
/// inline and the opening below written without `inline` (SF-C1), with no member
/// (the group is skipped), so it votes `keep`. The other reading renames the
/// opening with the group's units.
const OPEN2_DEP: &str = "#pragma once\ninline namespace legacy {}\n";

fn open2_a(units: &str) -> String {
    format!(
        "#include \"dep/d.h\"\n#ifdef X\n#include \"dep/l.h\"\n#endif\nnamespace legacy {{\n#ifndef X\n{units}#endif\n}}\n"
    )
}

#[test]
fn open1_a_contested_refusal_pins_the_replace_s_subjects_and_staying_them_keeps() {
    let f = "inline int f() { return 1; }\n";
    let a = open2_a(f);
    let files = [("dep/d.h", UNITS_DEP), ("dep/l.h", OPEN2_DEP), ("a.cpp", a.as_str())];
    for (i, o) in both_orders(&["-DX"], &[]).iter().enumerate() {
        // OPEN-2: each reading alone keeps under `stay legacy::f()`; together they
        // did not, since `-DX`'s skipped group made the block `Mixed` (a rename with
        // no subject, which `-DX`'s keep contested, `pin none`). The other reading
        // read that group: the block is `AllStayers`.
        let name = format!("open1-sfc1-{i}");
        let lp = pin_loop(&name, &rule(), "", &files, Some(o));
        assert_refused_then_kept(
            &name,
            &lp,
            &["refuse(contested) a.cpp:5:11 pin legacy::f()"],
            &files,
            Some(o),
        );
        assert_eq!(lp.policy, "stay legacy::f()\n", "{name}");
        // Everything staying from the start: no refusal, nothing edited.
        let name = format!("open1-sfc1-stay-all-{i}");
        let lp = pin_loop(&name, &rule(), "stay legacy::*\n", &files, Some(o));
        assert_eq!(
            (&lp.end, lp.rounds, post(&lp, "a.cpp")),
            (&End::Converged, 1, a.clone()),
            "{name}"
        );
    }

    // The pin set is the union of the subjects of every reading's replace: `-DY`
    // renames with `f`, the reading with neither with `g`.
    let a = "#ifdef X\n#include \"dep/l.h\"\n#endif\nnamespace legacy {\n#ifdef Y\ninline int f() { return 1; }\n#elif !defined(X)\ninline int g() { return 2; }\n#endif\n}\n";
    let files = [("dep/l.h", OPEN2_DEP), ("a.cpp", a)];
    let o: [(&str, &[&str]); 3] = [("a.cpp", &["-DX"]), ("a.cpp", &["-DY"]), ("a.cpp", &[])];
    let lp = pin_loop("open1-union", &rule(), "", &files, Some(&o));
    assert_refused_then_kept(
        "open1-union",
        &lp,
        &["refuse(contested) a.cpp:4:11 pin legacy::f(), legacy::g()"],
        &files,
        Some(&o),
    );

    // Two units, one reading: both pinned.
    let a = open2_a("inline int f() { return 1; }\nstruct S {};\n");
    let files = [("dep/d.h", UNITS_DEP), ("dep/l.h", OPEN2_DEP), ("a.cpp", a.as_str())];
    let o = both_orders(&["-DX"], &[]);
    let lp = pin_loop("open1-two", &rule(), "", &files, Some(&o[0]));
    assert_refused_then_kept(
        "open1-two",
        &lp,
        &["refuse(contested) a.cpp:5:11 pin legacy::f(), legacy::S"],
        &files,
        Some(&o[0]),
    );
}

#[test]
fn open1_every_contested_pin_parses_back_as_a_stay_the_resolver_accepts() {
    // SF-D1's round trip for the pins of a `contested` refusal: each unit kind in the
    // group the keeping reading skips. A unit with no key is no subject: the replace
    // pins nothing a stay could name, which the invariant (`pin none` listed with
    // its reason, and not cured by staying everything) checks.
    let o = both_orders(&["-DX"], &[]);
    for (t, u, pins) in UNITS {
        let name = format!("open1-units-{t}");
        let a = open2_a(u);
        let files = [("dep/d.h", UNITS_DEP), ("dep/l.h", OPEN2_DEP), ("a.cpp", a.as_str())];
        let lp = pin_loop(&name, &rule(), "", &files, Some(&o[0]));
        if let Some(p) = pins {
            let refused = format!("refuse(contested) a.cpp:5:11 pin {p}");
            // Fix round 4 (M4-R4 guard): the alias's `::legacy` names
            // nothing once the block moves (`dangling_target`), same pin.
            let target = format!("refuse(unsupported_role) a.cpp:7:16 pin {p}");
            let mut want = vec![refused.as_str()];
            if *t == "namespace-alias-self" {
                want.push(target.as_str());
            }
            assert_refused_then_kept(&name, &lp, &want, &files, Some(&o[0]));
        } else if *t == "using-enum" {
            // OPEN-3: listed in `UNCURABLE_HERE`; nothing is edited.
            let none = BTreeSet::from(["refuse(contested) a.cpp:5:11 pin none".to_owned()]);
            assert_eq!((&lp.end, lp.rounds, &lp.refusals[0]), (&End::PinNone, 1, &none), "{name}");
            assert_eq!(post(&lp, "a.cpp"), a, "{name}");
        } else {
            // A block-scope `extern` only: kept as in SF-D1, nothing to refuse.
            assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 1, a.clone()));
        }
    }
}

#[test]
fn open2_a_group_no_reading_read_still_makes_the_block_mixed() {
    // Every unit stays; the `#elif defined(Y)` group is read by no reading, so it may
    // hold a mover (`09` §5.2): the block is `Mixed` and WP-193 renames it whole
    // (N-D2). With a reading of it, every group was read: nothing is edited.
    let a = "namespace legacy {\n#ifdef X\ninline int f() { return 1; }\n#elif defined(Y)\ninline int g() { return 2; }\n#else\ninline int h() { return 3; }\n#endif\n}\n";
    let files = [("a.cpp", a)];
    let two: [(&str, &[&str]); 2] = [("a.cpp", &["-DX"]), ("a.cpp", &[])];
    let lp = pin_loop("open2-unread", &rule(), "stay legacy::*\n", &files, Some(&two));
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{MIXED}: {:?}", lp.refusals);
    assert!(post(&lp, "a.cpp").starts_with("namespace acme {"), "{MIXED}");
    image_compiles("open2-unread", &lp, Some(&two));
    let three: [(&str, &[&str]); 3] = [("a.cpp", &["-DX"]), ("a.cpp", &["-DY"]), ("a.cpp", &[])];
    let lp = pin_loop("open2-read", &rule(), "stay legacy::*\n", &files, Some(&three));
    assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 1, a.to_owned()));
}
