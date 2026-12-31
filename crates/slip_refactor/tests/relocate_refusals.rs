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

use common::{oracle, proc};

use std::collections::{BTreeMap, BTreeSet};

use common::migrate_driver::{CaseError, CaseResult, run_inline_case, run_inline_case_wraps};
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_kiln::{ParseOptions, Unit};
use slip_model::edits::{PinSite, Place, Reason};
use slip_model::hash::content_digest;
use slip_model::migrate::{
    BlockDisposition, BlockRefusal, BlockRefusalKind, FileBasisPart, MigrateRule, Policy,
    consult_stay_key,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, Derived, FileSource, FoldOptions, Wraps, fold};
use slip_refactor::relocate::requalify::Survey;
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
    last: Option<CaseResult>,
    _earlier: Vec<CaseResult>,
    _error: Option<CaseError>,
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

/// Runs the case to the end of the `--on-refusal pin` loop, folding `Unwired` as
/// production does.
fn pin_loop(
    name: &str,
    r: &MigrateRule,
    base_policy: &str,
    files: &[(&str, &str)],
    obs: Obs<'_>,
) -> Loop {
    pin_loop_wraps(name, r, base_policy, files, obs, Wraps::Unwired)
}

/// [`pin_loop`] folding under `wraps`. Under `Wired` the map still writes no wrap
/// (WP-194, K6a), so such a loop pins the fold's answer and the map's refusal
/// paths, never an image.
fn pin_loop_wraps(
    name: &str,
    r: &MigrateRule,
    base_policy: &str,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    wraps: Wraps,
) -> Loop {
    let mut policy = base_policy.to_owned();
    let mut stays: BTreeSet<String> = BTreeSet::new();
    let mut refusals = Vec::new();
    let mut earlier = Vec::new();
    for round in 1..=6 {
        let tag = format!("{name}-r{round}");
        let res = match run_inline_case_wraps(
            &tag,
            r.clone(),
            &policy,
            files,
            &[],
            "verified",
            &[],
            obs,
            wraps,
            &[],
        ) {
            Ok(res) => res,
            Err(e) => {
                return Loop {
                    end: End::PlanError(e.to_string()),
                    rounds: round,
                    policy,
                    refusals,
                    last: None,
                    _earlier: earlier,
                    _error: Some(e),
                };
            }
        };
        if let Some(e) = &res.fold_error {
            let end = End::FoldError(e.clone());
            return Loop {
                end,
                rounds: round,
                policy,
                refusals,
                last: Some(res),
                _earlier: earlier,
                _error: None,
            };
        }
        refusals.push(res.rendered_refusals.clone());
        let (none, names) = pins_of(&res.rendered_refusals);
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
            return Loop {
                end,
                rounds: round,
                policy,
                refusals,
                last: Some(res),
                _earlier: earlier,
                _error: None,
            };
        }
        for n in new {
            policy.push_str("stay ");
            policy.push_str(&n);
            policy.push('\n');
            stays.insert(n);
        }
        earlier.push(res);
    }
    panic!("{name}: the pin loop did not end in 6 rounds: {refusals:?}");
}

/// The cases of this file whose loop renders `pin none`, each with the reason no
/// stay set cures it (WP-193 FR4, WD4).
const UNCURABLE_HERE: &[(&str, &str, &str)] = &[
    // Empty from WP-193 package K3: its three entries (`open1-units-using-enum`,
    // `open3-*`, `sf-e1-unread-sfc1`: a renaming reading with no unit, `contested`
    // `pin none`) now refuse `include_split` at the fold, whose readings disagree on
    // the entity's inline flag, with no mover left to pin: the block keeps.
    //
    // WP-249 FR1 (MF-1): a name that reaches a staying entity through an inline
    // root it does not write refuses `inline_view` until Kiln's KR-5 respell query
    // (ledger row 111). Its pins are the units of the route's declarations and the
    // holder; once those stay nothing is left to pin, and staying everything keeps
    // the name exactly as it is, so the refusal stays: an over-refusal, never a
    // wrong answer. Every case of this file: `inline_view` is R4's reason only.
    ("", "refuse(inline_view) ", R4_UNTIL_KR5),
];

/// Why an R4 `inline_view` refusal outlives every stay (WP-249 FR1, MF-1).
const R4_UNTIL_KR5: &str = "R4: an unwritten inline component is refused until Kiln KR-5 answers the respelling (ledger row 111)";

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

type TreeAnswer<R> = (case_scratch::Scratch, Tree, R);

/// Compiles every observer's translation unit of `post` with its flags under
/// `clang++-19 -std=c++20`, making an inline namespace reopened as non-inline
/// an error (it changes lookup). `Err` names the first that fails.
fn compile(
    tag: &str,
    post: &BTreeMap<String, Vec<u8>>,
    obs: Obs<'_>,
) -> TreeAnswer<Result<(), String>> {
    compile_with(tag, post, obs, &["-Werror=inline-namespace-reopened-noninline"])
}

/// [`compile`] with `extra` flags in place of its `-Werror`: for an image whose
/// pre-image already reopens an inline namespace as non-inline (SF-C1).
fn compile_with(
    tag: &str,
    post: &BTreeMap<String, Vec<u8>>,
    obs: Obs<'_>,
    extra: &[&str],
) -> TreeAnswer<Result<(), String>> {
    let pairs: Vec<(&str, &[u8])> = post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, &format!("{tag}-cxx"), &pairs).unwrap();
    let root = tree.root();
    common::migrate_driver::dirlinks(root, post);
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
    let compiled = (|| {
        for (tu, flags) in tus {
            let out = oracle::oracle()
                .compile()
                .args(["-std=c++20", "-fsyntax-only"])
                .args(extra)
                .arg(format!("-I{}", root.display()))
                .args(&flags)
                .arg(root.join(&tu))
                .current_dir(root)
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
    })();
    (tree_parent, tree, compiled)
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
    let (_compile_scratch, _compile_tree, compiled) = compile(name, &last.actual_post, obs);
    compiled.unwrap();
}

/// WP-193 package K1: a `--to` writing more than one component past the parent
/// of `--from` is refused at the rule (`to_tail`, cause `kiln/opening-header`,
/// until Kiln records each opening's header), before any edit.
fn assert_to_tail(name: &str, lp: &Loop) {
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("to_tail") && e.contains("kiln/opening-header")),
        "{name}: {:?}: {:?}",
        lp.end,
        lp.refusals
    );
    assert_eq!(lp.rounds, 1, "{name}: refused at the rule, before any edit");
}

/// WP-193 package K1, predicate (b): something other than the destination
/// namespace bears a component `--to` writes, so every renamed opening refuses
/// `to_ambiguous` pinning its movers; the pinned run converges and edits no
/// file, and the image compiles.
fn assert_ambiguous_kept(name: &str, lp: &Loop, files: &[(&str, &str)], obs: Obs<'_>) {
    let first = lp.refusals.first().cloned().unwrap_or_default();
    assert!(
        first.iter().any(|l| l.starts_with("refuse(to_ambiguous) ")),
        "{name}: {:?}: {:?}",
        lp.end,
        lp.refusals
    );
    assert_converged(name, lp, obs);
    for (f, text) in files {
        assert_eq!(post(lp, f), *text, "{name}: {f} was edited");
    }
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
    // WP-193 package K1: `--to acme::v2` is refused at the rule in every order.
    for (i, o) in orders.iter().enumerate() {
        let name = format!("wb3-one-site-order{i}");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", a)], Some(o));
        assert_to_tail(&name, &lp);
    }
    // The single-component rename of the same opening renames in every order (the
    // attribute is kept as written; the opening's entity is non-inline).
    let mut finals = BTreeSet::new();
    for (i, o) in orders.iter().enumerate() {
        let name = format!("wb3-one-site-single-order{i}");
        let lp = pin_loop(&name, &rule(), "", &[("a.cpp", a)], Some(o));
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
    // WP-193 package K1: refused at the rule under `--to acme::v2`; under `--to
    // acme` the block is all stayers and is kept.
    let lp = pin_loop("wb3-keep", &multi(), "stay legacy::s()\n", &[("a.cpp", a)], None);
    assert_to_tail("wb3-keep", &lp);
    let lp = pin_loop("wb3-keep-single", &rule(), "stay legacy::s()\n", &[("a.cpp", a)], None);
    assert_converged("wb3-keep-single", &lp, None);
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
    // WP-193 package K1: such a `--to` is refused at the rule (`to_tail`).
    let lp = pin_loop("wb1-prefix", &multi(), "", &[("dep/acme.h", dep), ("a.cpp", a)], None);
    assert_to_tail("wb1-prefix", &lp);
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
        (
            "through-inline",
            "inline namespace v1 {\nnamespace acme {}\n}\n",
            "reached through an inline namespace",
        ),
    ];
    for (tag, decl, what) in cases {
        let a = format!("{decl}{legacy}");
        assert_to_not_namespace(&format!("wb2-{tag}"), &rule(), &[("a.cpp", &a)], what);
    }
    // A prefix that is a namespace and a last component that is not (WP-193
    // package K1: the multi-component tail of the old cases is refused at the
    // rule, so the prefix is the shared parent of `--from` and `--to`).
    let nested = MigrateRule::parse("p::legacy", "p::acme").unwrap();
    let a = "namespace p {\nstruct acme {};\n}\nnamespace p::legacy {\ninline int f() { return 1; }\n}\n";
    assert_to_not_namespace("wb2-component", &nested, &[("a.cpp", a)], "`p::acme` is a class");
    for (tag, a) in [
        ("wb2-component-multi", format!("namespace acme {{\nstruct v2 {{}};\n}}\n{legacy}")),
        ("wb2-prefix-multi", format!("struct acme {{}};\n{legacy}")),
    ] {
        let lp = pin_loop(tag, &multi(), "", &[("a.cpp", &a)], None);
        assert_to_tail(tag, &lp);
    }
    // Through an unnamed namespace: Kiln's table at global scope holds no `acme`
    // (an unnamed namespace is reached by a using-directive, not by the table), so
    // predicate (a) resolves nothing and predicate (b) refuses the namespace
    // `acme` that is not the destination (`to_ambiguous`), pinning the movers.
    let a = format!("namespace {{\nnamespace acme {{}}\n}}\n{legacy}");
    let files = [("a.cpp", a.as_str())];
    let lp = pin_loop("wb2-through-unnamed", &rule(), "", &files, None);
    assert_ambiguous_kept("wb2-through-unnamed", &lp, &files, None);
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
    // WP-193 package K1 re-blesses the first four: predicate (b) refuses any
    // declaration bearing the name `acme` other than the destination namespace
    // (`to_ambiguous`, an over-refusal the revisit accepts: a fresh root name is
    // used for nothing else), pinning the movers; the pinned run renames nothing.
    // The last (the destination namespace itself) renames.
    for (i, decl) in decls.iter().enumerate() {
        let a = format!("{decl}{legacy}");
        let name = format!("wb2-not-a-member-{i}");
        let files = [("a.cpp", a.as_str())];
        let lp = pin_loop(&name, &rule(), "", &files, None);
        if i + 1 < decls.len() {
            assert_ambiguous_kept(&name, &lp, &files, None);
            continue;
        }
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int f()"), "{name}");
        // WP-223 Part 2: empty owned pre-existing destination verifies through `slip verify` (`DECL` v6).
        assert_verified(
            &name,
            verify_wa_k1(&name, &files, &lp.last.as_ref().unwrap().actual_post, ""),
        );
    }
}

// ---------------------------------------------------------------------------
// SF-B1: the three views of one header.

/// WP-394 (design breadth plan §4.2, the `nested-*` family): under a nested rule
/// (`outer::legacy => outer::acme`) the new name `acme` captured by a local, by a
/// member or by a sibling namespace of the parent is a block refusal
/// (`to_ambiguous`), as under a root rule, and nothing is edited. Moving would
/// make `acme::` at the capture site find the other entity, so only Kiln's
/// lookup of the new spelling there could cure it; none is claimed.
#[test]
fn wp394_nested_rule_capture_of_the_new_name_is_refused() {
    let nested = MigrateRule::parse("outer::legacy", "outer::acme").unwrap();
    let legacy = "namespace outer {\nnamespace legacy {\nstruct T { int v = 1; };\ninline int f() { return 1; }\n}\n";
    for (tag, a) in [
        (
            "local",
            format!("{legacy}inline int g() {{ int acme = 2; return legacy::f() + acme; }}\n}}\n"),
        ),
        (
            "member",
            format!(
                "{legacy}struct S {{\n  struct acme {{}};\n  int m() {{ return legacy::f(); }}\n}};\n}}\n"
            ),
        ),
        (
            "sibling",
            format!(
                "{legacy}namespace other {{\nnamespace acme {{ inline int z() {{ return 3; }} }}\n\
                 inline int g() {{ return legacy::f() + acme::z(); }}\n}}\n}}\n"
            ),
        ),
    ] {
        let name = format!("wp394-capture-{tag}");
        let files = [("a.cpp", a.as_str())];
        let lp = pin_loop(&name, &nested, "", &files, None);
        assert_ambiguous_kept(&name, &lp, &files, None);
    }
}

/// WP-394 (the `nested-*` family): an inline `--from` under a nested rule. The
/// opening keeps `inline` and renames its namespace; the name written through
/// the inline namespace's parent (`outer::f()`) is respelled through the new
/// name, as Kiln resolved it to `outer::legacy::f`. Clang accepts the image.
/// (A unit of its own: an inline namespace must be inline at its first opening
/// in every unit, so it shares no run with the other shapes.)
#[test]
fn wp394_nested_rule_inline_from_is_renamed_in_place() {
    let nested = MigrateRule::parse("outer::legacy", "outer::acme").unwrap();
    let a = "namespace outer {\ninline namespace legacy {\ninline int f() { return 1; }\n}\n}\n\
             int use() { return outer::f() + outer::legacy::f(); }\n";
    let lp = probe("wp394-inline", &nested, "", &[("a.cpp", a)], None);
    assert_eq!(lp.end, End::Converged, "{:?}", lp.refusals);
    assert_eq!(
        post(&lp, "a.cpp"),
        "namespace outer {\ninline namespace acme {\ninline int f() { return 1; }\n}\n}\n\
         int use() { return outer::acme::f() + outer::acme::f(); }\n"
    );
}

/// What `main` returns from `file` in `dir`, with GCC 13 where the host has it and Clang.
fn returned(dir: &std::path::Path, file: &str) -> Vec<Option<i32>> {
    let gcc = oracle::find_subject(&["g++-13"]).map(|gcc| gcc.command());
    let compilers = gcc.into_iter().chain([oracle::oracle().link()]);
    compilers
        .map(|mut compiler| {
            let exe = dir.join("program");
            // GCC looks for its linker there.
            compiler.env("PATH", std::env::var_os("PATH").unwrap());
            let out = compiler.arg("-std=c++20").arg(dir.join(file)).arg("-o").arg(&exe);
            let out = out.output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            proc::built(&exe).status().unwrap().code()
        })
        .collect()
}

/// WP-394 (the `nested-*` family; a follow-up, not a nested shape), the same under the root
/// rule (`legacy => acme`) as under the nested one. An alias chain (`namespace L =
/// outer::legacy; namespace M = L;`) to a namespace that moves whole: `L` is respelled (design
/// 09 U3), `M` and each use keep their text, and the program returns 2 as before. The alias
/// was kept before, and named a namespace that no longer exists.
#[test]
fn wp394_alias_chain_to_a_moved_namespace_is_respelled() {
    for (from, to, target) in
        [("outer::legacy", "outer::acme", "outer::acme"), ("legacy", "acme", "::acme")]
    {
        let r = MigrateRule::parse(from, to).unwrap();
        let (open, close) =
            if from == "legacy" { ("", "") } else { ("namespace outer {\n", "}\n") };
        let program = |name: &str, target: &str| {
            format!(
                "{open}namespace {name} {{\ninline int f() {{ return 1; }}\n}}\n{close}\
                 namespace L = {target};\nnamespace M = L;\n\
                 int main() {{ return L::f() + M::f(); }}\n"
            )
        };
        let name = format!("wp394-alias-chain-{}", from.len());
        let before = program("legacy", from);
        let lp = pin_loop(&name, &r, "", &[("a.cpp", &before)], None);
        assert_eq!(lp.end, End::Converged, "{name}: {:?}", lp.refusals);
        assert_eq!(post(&lp, "a.cpp"), program("acme", target), "{name}");
        let image = lp.last.as_ref().unwrap().actual_post.clone();
        let (_scratch, tree, compiled) = compile(&name, &image, None);
        compiled.unwrap();
        std::fs::write(tree.root().join("before.cpp"), &before).unwrap();
        for file in ["before.cpp", "a.cpp"] {
            let codes = returned(tree.root(), file);
            assert!(codes.iter().all(|&code| code == Some(2)), "{name}: {file}: {codes:?}");
        }
    }
}

/// Moves `legacy` to `acme` in `u.h`, which is the text `unit` after its includes, and expects
/// `image` there in the first round. `dep/dep.h` (read-only) and `own.h` (owned) hold the
/// namespaces that an alias names. The image compiles, and the program returns 0 with it as
/// before.
#[track_caller]
fn wp1036(name: &str, policy: &str, [dep, own]: [&str; 2], unit: &str, image: &str) {
    const HEAD: &str = "#pragma once\n#include \"dep/dep.h\"\n#include \"own.h\"\n";
    let main = |root: &str| {
        format!("#include \"u.h\"\nint main() {{ return {root}::proj::unit::h() == 1 ? 0 : 1; }}\n")
    };
    let (dep, own) = (format!("#pragma once\n{dep}"), format!("#pragma once\n{own}"));
    let (unit, before) = (format!("{HEAD}{unit}"), main("legacy"));
    let files = [("dep/dep.h", &*dep), ("own.h", &own), ("u.h", &unit), ("a.cpp", &before)];
    let name = format!("wp1036-{name}");
    let lp = pin_loop(&name, &rule(), policy, &files, None);
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{name}: {:?}", lp.refusals);
    assert_eq!(post(&lp, "u.h"), format!("{HEAD}{image}"), "{name}");
    let post = lp.last.as_ref().unwrap().actual_post.clone();
    let (_scratch, tree, compiled) = compile(&name, &post, None);
    compiled.unwrap();
    let old = tree.root().join("old");
    std::fs::create_dir_all(old.join("dep")).unwrap();
    for (file, text) in files {
        std::fs::write(old.join(file), text).unwrap();
    }
    for dir in [&*old, tree.root()] {
        let codes = returned(dir, "a.cpp");
        assert!(codes.iter().all(|&code| code == Some(0)), "{name}: {}: {codes:?}", dir.display());
    }
}

/// The read-only namespace that stays, and the owned one that moves.
const WP1036_STAYS: &str = "namespace legacy::vend {\nenum Id { real_id = 1 };\n\
    namespace sub { inline int one() { return 1; } }\n}\n\
    namespace legacy { namespace other = vend; }\n";
const WP1036_MOVES: &str = "namespace legacy::proj::inst { enum Id { real_id = 1 }; }\n";

/// WP-1036 (`spec/migrate.md`, the U3 decision): the target of an alias that moves with its
/// block finds its namespace by a relative name. The namespace is read-only and stays, so the
/// target is written from the root, as a using-directive's is. What is found through the alias
/// keeps its text, a second alias too.
#[test]
fn wp1036_an_alias_of_a_relative_name_of_a_namespace_that_stays_is_respelled() {
    let unit = |root: &str, text: &str| format!("namespace {root}::proj::unit {{\n{text}\n}}\n");
    for (name, before, after) in [
        (
            "stays",
            "namespace V = vend;\ninline V::Id h() { return V::real_id; }",
            "namespace V = ::legacy::vend;\ninline V::Id h() { return V::real_id; }",
        ),
        (
            "stays-qualified",
            "namespace V = vend::sub;\ninline int h() { return V::one(); }",
            "namespace V = ::legacy::vend::sub;\ninline int h() { return V::one(); }",
        ),
        (
            "stays-unused",
            "namespace V = vend;\ninline int h() { return 1; }",
            "namespace V = ::legacy::vend;\ninline int h() { return 1; }",
        ),
        (
            "stays-block",
            "inline int h() { namespace V = vend; return V::real_id; }",
            "inline int h() { namespace V = ::legacy::vend; return V::real_id; }",
        ),
        (
            "stays-chain",
            "namespace V = vend;\nnamespace W = V;\ninline int h() { return W::real_id; }",
            "namespace V = ::legacy::vend;\nnamespace W = V;\ninline int h() { return W::real_id; }",
        ),
        // The target is a read-only alias. The namespace that holds it is before it.
        (
            "stays-alias",
            "namespace V = other;\ninline int h() { return V::real_id; }",
            "namespace V = ::legacy::other;\ninline int h() { return V::real_id; }",
        ),
    ] {
        wp1036(name, "", [WP1036_STAYS, ""], &unit("legacy", before), &unit("acme", after));
    }
}

/// WP-1036: the same where nothing is lost. A relative name of a namespace that moves too, at
/// namespace scope and in a function, a rooted name, and one at file scope that a directive before
/// it still finds keep their text.
#[test]
fn wp1036_an_alias_whose_target_is_found_in_the_image_keeps_its_text() {
    const USE: &str = "inline int h() { return V::real_id; }";
    const LEGACY: &str = "using namespace legacy;";
    let pair = format!("{LEGACY} namespace acme {{ }} using namespace ::acme;");
    for (name, own, dep, file, text) in [
        ("moves", WP1036_MOVES, "", "", format!("namespace V = inst;\n{USE}")),
        (
            "moves-block",
            WP1036_MOVES,
            "",
            "",
            "inline int h() { namespace V = inst; return V::real_id; }".into(),
        ),
        ("rooted", "", WP1036_STAYS, "", format!("namespace V = ::legacy::vend;\n{USE}")),
        ("stays-file", "", WP1036_STAYS, "namespace V = vend;", USE.into()),
        ("moves-file", WP1036_MOVES, WP1036_STAYS, "namespace V = proj::inst;", USE.into()),
    ] {
        let unit = |root: &str, directive: &str| {
            let file =
                if file.is_empty() { String::new() } else { format!("{directive}\n{file}\n") };
            format!("{file}namespace {root}::proj::unit {{\n{text}\n}}\n")
        };
        wp1036(name, "", [dep, own], &unit("legacy", LEGACY), &unit("acme", &pair));
    }
}

/// WP-1036: the alias is in a function that stays, and its namespace moves: the target has the
/// spelling of the destination.
#[test]
fn wp1036_an_alias_that_stays_names_a_moved_namespace_by_its_new_name() {
    let unit = |target: &str| {
        format!(
            "namespace legacy::proj::unit {{\n\
             inline int h() {{ namespace V = {target}; return V::real_id; }}\n}}\n"
        )
    };
    let policy = "stay legacy::proj::unit::h\n";
    let image = unit("::acme::proj::inst");
    wp1036("block-stays", policy, ["", WP1036_MOVES], &unit("inst"), &image);
}

/// WP-394, a shape that the plan finishes refusal-free with an image that clang rejects, under
/// both rules. It fails closed: `slip verify` rejects the image (`not_parsed`, "expected
/// namespace name"). Pinned so that the flip is seen when the plan stops writing it. A
/// using-directive for `--from` in one unit while another unit declares the destination
/// already: the directive is kept and the uses through it are respelled, so the kept
/// directive names nothing.
#[test]
fn wp394_known_fail_closed_directive_beside_destination() {
    for (from, to, parent) in [("outer::legacy", "outer::acme", "outer::"), ("legacy", "acme", "")]
    {
        let r = MigrateRule::parse(from, to).unwrap();
        let (open, close) =
            if parent.is_empty() { ("", "") } else { ("namespace outer {\n", "}\n") };
        let dest = format!(
            "{open}namespace acme {{ inline int e() {{ return 6; }} }}\nnamespace legacy {{\ninline int f() {{ return 1; }}\n}}\n{close}\
             int u() {{ return {parent}legacy::f() + {parent}acme::e(); }}\n"
        );
        let directive = format!(
            "{open}namespace legacy {{\ninline int g() {{ return 1; }}\n}}\n{close}\
             using namespace {parent}legacy;\nint w() {{ return g(); }}\n"
        );
        let name = format!("wp394-fail-closed-directive-{}", from.len());
        let files = [("a.cpp", dest.as_str()), ("b.cpp", directive.as_str())];
        let lp = pin_loop(&name, &r, "", &files, None);
        assert_eq!(lp.end, End::Converged, "{name}: {:?}", lp.refusals);
        let image = lp.last.as_ref().unwrap().actual_post.clone();
        let text = post(&lp, "b.cpp");
        assert!(
            text.contains(&format!("using namespace {parent}legacy;"))
                && text.contains(&format!("::{parent}acme::")),
            "{name}: {text}"
        );
        let (_scratch, _tree, compiled) = compile(&name, &image, None);
        let err = compiled.unwrap_err();
        assert!(err.contains("expected namespace name"), "{name}: {err}");
    }
}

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
    let (none, pins) = pins_of(&lp.refusals[0]);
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
    // Until WP-252 the root was renamed and the member-level refusal failed the run
    // closed (`unplanned_refusal` at a.cpp:2:1). From WP-252 (H-F, `Unwired`) the
    // root refuses `stay_not_honoured` beside it, pinning its subtree movers, and the
    // pinned run keeps every file (name kept: `docs/wp/WP-193.md` R4a cites it).
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\n#include \"inc.h\"\ninline int k() { return 2; }\n}\n";
    let files = [("inc.h", inc), ("a.cpp", a)];
    let lp = pin_loop("sf-b2-member", &rule(), "stay legacy::s()\n", &files, None);
    assert_refused_then_kept(
        "sf-b2-member",
        &lp,
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k(), legacy::m()"],
        &files,
        None,
    );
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
    // Until WP-252 what failed closed was the member-level `#include` of the two-view
    // header inside a.cpp's renamed root (a.cpp:2:1). From WP-252 a.cpp's root holds
    // the stayer and refuses `stay_not_honoured` (planned); b.cpp's root has no stayer
    // (`legacy::w::sub::s()` is not asked to stay), is renamed, and the member-level
    // refusal of `s`'s two readings inside it (sub.h:3:1) fails the run closed. So an
    // unplanned refusal is still reachable under `Unwired` when a multi-view header's
    // nested opening sits in another observer's renamed root (WP-252 handback).
    assert_unplanned("sf-b2-nested", &lp, "sub.h:3:1", "include_split");

    // The cure (review 252 probe p16): stay `s` in both views. Each root then holds a
    // stayer and refuses `stay_not_honoured` pinning its own view's `f`; the pinned run
    // keeps every file, and a dependency naming `legacy::sub::s()` still compiles.
    let u = dep_use("legacy::sub::s()");
    let a = "namespace legacy {\n#include \"sub.h\"\n}\n#include \"dep/u.h\"\n\
             int ua() { return legacy::sub::f() + use_dep(); }\n";
    let files = [("sub.h", sub), ("dep/u.h", u.as_str()), ("a.cpp", a), ("b.cpp", b)];
    h_f_case(
        "sf-b2-nested-cure",
        "stay legacy::sub::s()\nstay legacy::w::sub::s()\n",
        &files,
        &[
            "refuse(stay_not_honoured) a.cpp:1:1 pin legacy::sub::f()",
            "refuse(stay_not_honoured) b.cpp:1:1 pin legacy::w::sub::f()",
        ],
        None,
    );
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
) -> TreeAnswer<Result<(), String>> {
    let (scratch, tree, plan) = plan_observer(tag, &[("a.cpp", src)], "a.cpp", patch);
    (scratch, tree, plan.map(|_| ()))
}

/// Folds `files` (every `.cpp` an observer) under `rule()`, lets `patch` change
/// `a.cpp`'s basis part (when it has one), and plans the observer `which` alone
/// under that basis.
fn plan_observer(
    tag: &str,
    files: &[(&str, &str)],
    which: &str,
    patch: impl FnOnce(&mut FileBasisPart),
) -> TreeAnswer<Result<MigratePlan, String>> {
    plan_observer_with(tag, &rule(), files, which, patch)
}

/// [`plan_observer`] under the rule `r`.
fn plan_observer_with(
    tag: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    which: &str,
    patch: impl FnOnce(&mut FileBasisPart),
) -> TreeAnswer<Result<MigratePlan, String>> {
    plan_observer_rules(tag, r, r, files, which, patch)
}

/// [`plan_observer_with`] folding under `wraps`.
fn plan_observer_wraps(
    tag: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    which: &str,
    wraps: Wraps,
) -> TreeAnswer<Result<MigratePlan, String>> {
    plan_observer_full(tag, r, r, files, which, wraps, |_| {})
}

/// [`plan_observer_with`] mapping and folding under `r` and planning under
/// `r_plan` (a plan run whose rule the fold would have refused).
fn plan_observer_rules(
    tag: &str,
    r: &MigrateRule,
    r_plan: &MigrateRule,
    files: &[(&str, &str)],
    which: &str,
    patch: impl FnOnce(&mut FileBasisPart),
) -> TreeAnswer<Result<MigratePlan, String>> {
    plan_observer_full(tag, r, r_plan, files, which, Wraps::Unwired, patch)
}

/// [`plan_observer_rules`] folding under `wraps`.
fn plan_observer_full(
    tag: &str,
    r: &MigrateRule,
    r_plan: &MigrateRule,
    files: &[(&str, &str)],
    which: &str,
    wraps: Wraps,
    patch: impl FnOnce(&mut FileBasisPart),
) -> TreeAnswer<Result<MigratePlan, String>> {
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, tag, &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let abs_a = format!("{root_str}/a.cpp").into_bytes();
    let tag_requires_harness = tag == "same-product-plan";
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: if tag_requires_harness {
            vec![format!("{root_str}/dep").into_bytes()]
        } else {
            Vec::new()
        },
        rebuilt: Vec::new(),
    };
    let parse = |phase_round: u64| {
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.odr_uses = true;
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
    let mut opts = FoldOptions::new(r.clone(), ownership.clone(), wraps, Derived::Unwired);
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
    let r_p = r_plan.clone();
    let (_, plan) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let (opts, round) = parse(1);
            slip_kiln::parse_observer_with(&obs, Phase::Map, round, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let sites = Sites::new(unit, &ownership);
                let fref = |f: FileId| sites.file_ref(f);
                let product =
                    plan_unit(unit, &r_p, &ownership, req_id, &basis, &parts, &fref, &sp)?;
                if tag_requires_harness {
                    let (harness, survey) =
                        slip_refactor::relocate::harness::plan_unit_for_harness(
                            unit, &r_p, &ownership, req_id, &basis, &parts, &sp,
                        )?;
                    assert_harness_plan_parity(unit, &sp, &product, &harness, &survey);
                }
                Ok(product)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    (tree_parent, tree, plan.expect("the observer parsed a unit"))
}

fn assert_harness_plan_parity(
    unit: &Unit<'_>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    product: &MigratePlan,
    harness: &MigratePlan,
    survey: &Survey,
) {
    // The owned macro spells a reference from the read-only holder to a
    // mover. Since WP-373 that is tier-2 text: a claim site of the survey, no
    // class X body site.
    assert!(survey.body_sites.is_empty(), "{:?}", survey.body_sites);
    assert!(
        survey.sites.iter().any(|site| site.path.ends_with(b"a.cpp") && site.proposal != "reroot"),
        "expected the owned macro body's site: {:?}",
        survey.sites
    );
    let ast = unit.ast();
    let holder = ast
        .decls
        .ids()
        .find(|&d| slip_digest::display_name(ast, d) == "legacy::keep()")
        .expect("the read-only macro holder");
    let input =
        slip_digest::Input { ast, sm: unit.sm(), subject_path, inclusions: unit.inclusions() };
    let holder_id = slip_digest::query::Keys::new(&input).unit_id(holder).unwrap();
    // The holder's expansion is a landing of the tier-2 site, proposed by P0
    // like any landing: the product plan reads the holder's stay (WP-373).
    assert!(product.consulted.keys.binary_search(&consult_stay_key(&holder_id)).is_ok());
    assert_eq!(harness.edits, product.edits);
    assert_eq!(harness.pins, product.pins);
    assert_eq!(harness.consulted, product.consulted);
    assert_eq!(harness.counters, product.counters);
    assert!(survey.sites.iter().any(|site| site.proposal == "reroot"));
}

/// §6.6, MF-1. The harness adds its survey to the same product plan.
#[test]
fn migration_harness_uses_the_product_plan() {
    const CHILD: &str = "SLIP_PLAN_PARITY_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let output = proc::program(std::env::current_exe().unwrap())
            .args(["--exact", "migration_harness_uses_the_product_plan"])
            .env(CHILD, "1")
            .env("SLIP_HARNESS", "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stdout}\n{stderr}");
        assert!(
            stdout.lines().any(|line| line.starts_with("test result: ok. 1 passed;")),
            "{stdout}\n{stderr}"
        );
        return;
    }
    let files = [
        ("dep/keep.h", "namespace legacy { inline int keep() { return CALLG(); } }"),
        (
            "a.cpp",
            "namespace legacy { namespace a { inline int g() { return 1; } } }\n\
             #define CALLG() a::g()\n#include \"dep/keep.h\"\n\
             int use() { return legacy::a::g(); }",
        ),
    ];
    let (_plan_scratch, _plan_tree, plan) =
        plan_observer("same-product-plan", &files, "a.cpp", |_| {});
    plan.unwrap();
}

/// §6.6, MF-1. The reduced set supplies the pin loop with its refusal and
/// pins. The subsequent clean set no longer reports those refusals. The stayer
/// `anchor` needs a wrap through an inline namespace, which P-open refuses.
#[test]
fn migration_harness_counts_the_reduced_sets_refusals_and_pins() {
    use slip_refactor::relocate::harness::{collect_refusal_pins, count_edit_set_refusals};
    let files = [
        ("dep/keep.h", "namespace legacy { inline namespace sub { int anchor(); } }"),
        (
            "a.cpp",
            "#include \"dep/keep.h\"\n\
             namespace legacy { inline namespace sub { int anchor(); } int mover() { return 1; } }",
        ),
    ];
    let run = |name, policy| {
        run_inline_case(name, rule(), policy, &files, &[], "verified", &[], None)
            .unwrap()
            .edit_set
            .unwrap()
    };
    let first = run("harness-pin-source", "");
    let pins = collect_refusal_pins(&first);
    let counts = count_edit_set_refusals(&first);
    assert!(pins.has_blocking_refusal && !pins.has_pin_none);
    assert_eq!(pins.pin_keys.len(), 1);
    assert_eq!(counts.stay_not_honoured, 1);
    assert_eq!(counts.block_refusals.get("stay_not_honoured"), Some(&1));
    let pinned = run("harness-pinned-set", "stay legacy::mover()\n");
    assert!(!collect_refusal_pins(&pinned).has_blocking_refusal);
    assert!(count_edit_set_refusals(&pinned).block_refusals.is_empty());
}

#[test]
fn sf_b3_block_refusals_with_only_empty_pin_sets_are_an_error() {
    let src = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    // Unpatched, the block renames.
    let (_plan_scratch, _plan_tree, plan) = plan_patched("sf-b3-baseline", src, |_| {});
    plan.unwrap();
    // A block-level refusal with an empty pin set: the plan must not skip it (and
    // so rename the opening), it must fail.
    let (_err_scratch, _err_tree, err) = plan_patched("sf-b3-empty-pins", src, |part| {
        let b = &mut part.blocks[0];
        b.refusals = vec![BlockRefusal {
            lo: b.open_offset,
            hi: b.close_offset,
            kind: BlockRefusalKind::IncludeSplit,
            pins: Vec::new(),
        }];
    });
    let err = err.unwrap_err();
    assert!(err.contains("empty pin set") && err.contains("a.cpp:1:1"), "{err}");
}

#[test]
fn sf_b3_nested_opening_refusals_with_only_empty_pin_sets_are_an_error() {
    // The same at a nested opening of a renamed root (`namespace sub` at a.cpp:2:1).
    let src = "namespace legacy {\nnamespace sub {\ninline int f() { return 1; }\n}\n}\n";
    let (_plan_scratch, _plan_tree, plan) = plan_patched("sf-b3-nested-baseline", src, |_| {});
    plan.unwrap();
    let (_err_scratch, _err_tree, err) = plan_patched("sf-b3-nested-empty-pins", src, |part| {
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
    });
    let err = err.unwrap_err();
    assert!(err.contains("empty pin set") && err.contains("a.cpp:2:1"), "{err}");
}

#[test]
fn sf_b2_refusal_of_a_block_that_needs_no_rename_fails_closed() {
    // A block every unit of which stays (`AllStayers`) is kept; a basis refusal in it
    // is not one this package plans, so the run fails closed rather than vote `keep`
    // over it.
    let src = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let (_err_scratch, _err_tree, err) = plan_patched("sf-b2-all-stayers", src, |part| {
        let b = &mut part.blocks[0];
        let pins = vec![content_digest(b"legacy::f()")];
        b.disposition = BlockDisposition::AllStayers;
        b.refusals = vec![BlockRefusal {
            lo: b.open_offset,
            hi: b.close_offset,
            kind: BlockRefusalKind::IncludeSplit,
            pins,
        }];
    });
    let err = err.unwrap_err();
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
    let split = |which: &str| {
        let (scratch, tree, plan) =
            plan_observer(&format!("sf-b1-observer-{which}"), &files, which, |_| {});
        let plan = plan.unwrap();
        let pins: Vec<_> = plan
            .pins
            .unwrap_or_default()
            .iter()
            .filter(|e| e.reasons.contains(&Reason::IncludeSplit))
            .map(|e| e.pins.len())
            .collect();
        (scratch, tree, pins)
    };
    let (_a_scratch, _a_tree, a) = split("a.cpp");
    assert_eq!(a, [2]);
    let (_c_scratch, _c_tree, c) = split("c.cpp");
    assert_eq!(c, [2]);
}

#[test]
fn sf_b2_member_refusal_in_a_renamed_root_is_an_error_at_the_map() {
    // The basis holds a member-level refusal inside a root that is renamed.
    let src = "namespace legacy {\ninline int f() { return 1; }\ninline int g() { return 2; }\n}\n";
    let (_err_scratch, _err_tree, err) = plan_patched("sf-b2-member-patched", src, |part| {
        let b = &mut part.blocks[0];
        let lo = b.body_lo + 1;
        b.refusals = vec![BlockRefusal {
            lo,
            hi: lo + 1,
            kind: BlockRefusalKind::MacroBody,
            pins: Vec::new(),
        }];
    });
    let err = err.unwrap_err();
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
    // WP-193 package K1: the refusal was `nested_opening` under `--to acme::v2`,
    // now refused at the rule; an `inline_mismatch` (a non-inline `acme` in a
    // dependency) refuses the same opening with the same pins.
    let dep = "#pragma once\nnamespace acme { inline int x; }\n";
    let a = format!("#include \"dep/acme.h\"\n{a}");
    let files = [("dep/acme.h", dep), ("a.cpp", a.as_str())];
    let lp = pin_loop("n-b1", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin legacy::f(), sub::g()".to_owned()])
    );
    assert_converged("n-b1", &lp, None);
    assert_eq!(lp.rounds, 2);

    // The edit set's subjects display by the same name (what `slip migrate` prints
    // when no ownership fact names the key).
    let res =
        run_inline_case("n-b1-subjects", rule(), "", &files, &[], "refused", &[], None).unwrap();
    let set = res.edit_set.as_ref().unwrap();
    let shown: BTreeSet<&str> = set.subjects.iter().map(|s| s.display.as_str()).collect();
    assert!(shown.contains("legacy::f()") && !shown.contains("f()"), "{shown:?}");
}

#[test]
fn n_b2_two_refusals_at_one_site_render_both_reasons() {
    // One observer refuses the header root's opening for `include_split` (two views)
    // and `inline_mismatch` (an inline root, a non-inline `acme` in a dependency;
    // `nested_opening` under `--to acme::v2` until WP-193 package K1 refused that
    // `--to` at the rule).
    let x = "#pragma once\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"dep/acme.h\"\n#include \"x.h\"\n";
    let b = "namespace other {\n#include \"x.h\"\n}\n";
    let acme = "#pragma once\nnamespace acme { inline int x; }\n";
    let files = [("x.h", x), ("a.cpp", a), ("b.cpp", b), ("dep/acme.h", acme)];
    let lp = pin_loop("n-b2-one-observer", &rule(), "", &files, None);
    let first = &lp.refusals[0];
    assert!(first.iter().any(|l| l.starts_with("refuse(include_split) x.h:2:1 ")), "{first:?}");
    assert!(first.iter().any(|l| l.starts_with("refuse(inline_mismatch) x.h:2:1 ")), "{first:?}");
    assert_converged("n-b2-one-observer", &lp, None);
    let set = lp.last.as_ref().unwrap();
    assert!(set.edit_set.as_ref().unwrap().pins.is_empty());

    // Two observers: `-DX` refuses `inline_mismatch` (an inline root, a non-inline
    // `acme` in a dependency), and the header's two views refuse `include_split`;
    // both reasons reach the opening's site. (Until fix round 7 the second reason
    // was `crossing`, from an opening `OPEN(legacy)` whose name is a macro
    // argument; fix rounds 7 to 9 refused it `inline_mismatch` in both observers.
    // From package K1 the `-DX` observer, whose entity is inline, refuses
    // `inline_mismatch`; the other observer's entity is non-inline, below.)
    let h = "#pragma once\ninline namespace legacy {\ninline int k() { return 3; }\n}\n";
    let a = "#ifdef X\n#include \"dep/acme.h\"\n#include \"h.h\"\n#else\nnamespace other {\n#include \"h.h\"\n}\n#endif\n";
    let acme = "#pragma once\nnamespace acme { inline int x; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("dep/acme.h", acme)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("a.cpp", &[])];
    let lp = pin_loop("n-b2-two-observers", &rule(), "", &files, Some(obs));
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from([
            "refuse(include_split) h.h:2:1 pin legacy::k()".to_owned(),
            "refuse(inline_mismatch) h.h:2:1 pin legacy::k()".to_owned(),
        ])
    );
    assert_converged("n-b2-two-observers", &lp, Some(obs));
    // The old fixture: the `-DX` observer refuses `inline_mismatch` at the opening,
    // and (as until fix round 7, when the reader's refusal came first) the name
    // spelled as a macro argument refused `crossing` there too, until WP-193
    // package K3. From K3 the fold refuses first: the two observers' role rows
    // differ in the entity's inline flag (`include_split`), and the owned macro
    // writes the braces (`macro_body`, I-b).
    let a = concat!(
        "#ifdef X\n#include \"dep/acme.h\"\n#define INL inline\n#else\n#define INL\n#endif\n",
        "#define OPEN(N) INL namespace N {\n",
        "OPEN(legacy)\n",
        "inline int k() { return 3; }\n",
        "}\n",
    );
    let files = [("a.cpp", a), ("dep/acme.h", acme)];
    let lp = pin_loop("n-b2-macro-opening", &rule(), "", &files, Some(obs));
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from([
            "refuse(include_split) a.cpp:8:1 pin legacy::k()".to_owned(),
            "refuse(inline_mismatch) a.cpp:8:1 pin legacy::k()".to_owned(),
            "refuse(macro_body) a.cpp:8:1 pin legacy::k()".to_owned(),
        ])
    );
    assert_converged("n-b2-macro-opening", &lp, Some(obs));

    // WC3 (FR3): `nested_opening` is the fold's, pinned to the block's movers across
    // every observer, so both observers write it with the same pins.
    let a = concat!(
        "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n",
        "#define OPEN(N) INL namespace N {\n",
        "OPEN(legacy)\n",
        "inline int k() { return 3; }\n",
        "}\n",
    );
    // (WP-193 package K1: such a `--to` is refused at the rule.)
    let lp = pin_loop("n-b2-nested-basis", &multi(), "", &[("a.cpp", a)], Some(obs));
    assert_to_tail("n-b2-nested-basis", &lp);
}

#[test]
fn n_b2_pin_entry_carries_every_reason() {
    // WP-193 package K1: the second reason was `nested_opening` (`--to acme::v2`,
    // now refused at the rule); it is `inline_mismatch` here.
    let x = "#pragma once\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = "#include \"dep/acme.h\"\n#include \"x.h\"\n";
    let b = "namespace other {\n#include \"x.h\"\n}\n";
    let acme = "#pragma once\nnamespace acme { inline int x; }\n";
    let res = run_inline_case(
        "n-b2-entry",
        rule(),
        "",
        &[("x.h", x), ("a.cpp", a), ("b.cpp", b), ("dep/acme.h", acme)],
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
    assert_eq!(reasons, [Reason::IncludeSplit, Reason::InlineMismatch]);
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
    let (_compiled_scratch, _compiled_tree, compiled) = compile(name, &image, obs);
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

/// The note on every probe whose block is mixed: until WP-252 such a block was
/// renamed whole (the rename half of M3), moving its stayer; from WP-252 (rule
/// H-F, production `Unwired`) it refuses `stay_not_honoured` pinning its subtree
/// movers, and the pinned run keeps it (`docs/wp/WP-252.md`).
const MIXED: &str = "mixed block: H-F refuses until WP-194's wraps";

fn assert_fold_refused(name: &str, lp: &Loop, what: &str) {
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("to_not_namespace") && e.contains(what)),
        "{name}: {:?}",
        lp.end
    );
    assert_eq!(lp.rounds, 1, "{name}");
}

/// WP-252 H-F: round 1 refuses `stay_not_honoured` once at `site` pinning `pins`,
/// round 2 keeps `file` as written (`pre`). The pre-WP-252 image renamed the block
/// whole and moved the stayer the policy names.
fn assert_h_f_kept(name: &str, lp: &Loop, site_pins: &str, file: &str, pre: &str) {
    let r1 = BTreeSet::from([format!("refuse(stay_not_honoured) {site_pins}")]);
    assert_eq!((&lp.end, lp.rounds, &lp.refusals[0]), (&End::Converged, 2, &r1), "{name}: {MIXED}");
    assert_eq!(post(lp, file), pre, "{name}: {MIXED}");
}

#[test]
fn probe_stay_on_a_member_of_an_included_header_s_own_opening() {
    // The header's own opening is mixed; a.cpp's is all movers. (A member-level
    // `#include` instead fails closed: `sf_b2_member_level_include_split_fails_closed`.)
    let inc = "#pragma once\nnamespace legacy {\ninline int s() { return 0; }\ninline int m() { return 1; }\n}\n";
    let a = "#include \"inc.h\"\nnamespace legacy {\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-inc", &rule(), "stay legacy::s()\n", &[("inc.h", inc), ("a.cpp", a)], None);
    assert_h_f_kept("p-inc", &lp, "inc.h:2:1 pin legacy::m()", "inc.h", inc);
    assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int k()"));
}

#[test]
fn probe_stay_on_a_member_of_a_nested_namespace() {
    let a = "namespace legacy {\nnamespace sub {\ninline int s() { return 0; }\ninline int f() { return 1; }\n}\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-nested", &rule(), "stay legacy::sub::s()\n", &[("a.cpp", a)], None);
    assert_h_f_kept("p-nested", &lp, "a.cpp:1:1 pin legacy::sub::f(), legacy::k()", "a.cpp", a);
    // The nested namespace's only member stays: `sub` is all stayers, the root mixed.
    let a = "namespace legacy {\nnamespace sub {\ninline int s() { return 0; }\n}\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-nested-only", &rule(), "stay legacy::sub::s()\n", &[("a.cpp", a)], None);
    assert_h_f_kept("p-nested-only", &lp, "a.cpp:1:1 pin legacy::k()", "a.cpp", a);
}

#[test]
fn probe_stay_on_a_macro_made_declaration() {
    let a = "#define DECL(n, v) inline int n() { return v; }\nnamespace legacy {\nDECL(s, 0)\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-macro", &rule(), "stay legacy::s()\n", &[("a.cpp", a)], None);
    assert_h_f_kept("p-macro", &lp, "a.cpp:2:1 pin legacy::k()", "a.cpp", a);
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
    let a = "namespace legacy {\nstruct C { friend int g(C); };\ninline int g(C) { return 1; }\ninline int k() { return g(C{}); }\n}\n";
    let lp = probe("p-friend", &rule(), "stay legacy::g(legacy::C)\n", &[("a.cpp", a)], None);
    assert_h_f_kept("p-friend", &lp, "a.cpp:1:1 pin legacy::k()", "a.cpp", a);
    // An enumerator is not a unit; its enumeration is.
    let a = "namespace legacy {\nenum E { e0, e1 };\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-enum", &rule(), "stay legacy::E\n", &[("a.cpp", a)], None);
    assert_h_f_kept("p-enum", &lp, "a.cpp:1:1 pin legacy::k()", "a.cpp", a);
}

#[test]
fn probe_observers_disagree_on_whether_a_member_exists() {
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("a.cpp", &[])];
    let a = "namespace legacy {\n#ifdef X\ninline int s() { return 0; }\n#endif\ninline int k() { return 2; }\n}\n";
    let lp = probe("p-exists", &rule(), "stay legacy::s()\n", &[("a.cpp", a)], Some(obs));
    assert_h_f_kept("p-exists", &lp, "a.cpp:1:1 pin legacy::k()", "a.cpp", a);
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
    // A multi-component `--to` cannot be written on an inline opening: until WP-193
    // package K1 `nested_opening` pinned the nested member, which then stayed;
    // from K1 such a `--to` is refused at the rule (`to_tail`).
    let lp = probe("p-inline-inline-multi", &multi(), "", &[("a.cpp", a)], None);
    assert_to_tail("p-inline-inline-multi", &lp);
    // The pin's name is the one `stay` takes.
    let lp =
        probe("p-inline-inline-stay", &rule(), "stay legacy::v1::f()\n", &[("a.cpp", a)], None);
    assert_converged("p-inline-inline-stay", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a);
}

#[test]
fn probe_to_names_an_enum_or_concept_under_a_namespace() {
    // From WP-193 package K1 `legacy => acme::v2` is refused at the rule
    // (`to_tail`); the shapes are kept one level down, `acme::legacy => acme::v2`.
    let legacy = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a = format!("namespace acme {{\nenum class v2 {{ x }};\n}}\n{legacy}");
    let lp = probe("p-to-enum-multi", &multi(), "", &[("a.cpp", &a)], None);
    assert_to_tail("p-to-enum-multi", &lp);
    let r = rr("acme::legacy", "acme::v2");
    let legacy = "namespace acme {\nnamespace legacy {\ninline int f() { return 1; }\n}\n}\n";
    let a = format!("namespace acme {{\nenum class v2 {{ x }};\n}}\n{legacy}");
    let lp = probe("p-to-enum", &r, "", &[("a.cpp", &a)], None);
    assert_fold_refused("p-to-enum", &lp, "`acme::v2` is an enumeration");
    let a = format!("namespace acme {{\ntemplate <class T> concept v2 = true;\n}}\n{legacy}");
    let lp = probe("p-to-concept", &r, "", &[("a.cpp", &a)], None);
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
    // root. Until WP-252 the root was renamed and the nested `include_split` failed
    // the run closed (a.cpp:3:1). From WP-252 (H-F) the root refuses
    // `stay_not_honoured` pinning its subtree movers, and the pinned run keeps every
    // file (name kept: `docs/wp/WP-193.md` R4b cites it).
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int k() { return 2; }\n}\n";
    let files = [("inc.h", inc), ("a.cpp", a)];
    let lp = probe("sf-b2-nested-member", &rule(), "stay legacy::sub::s()\n", &files, None);
    assert_refused_then_kept(
        "sf-b2-nested-member",
        &lp,
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k(), legacy::sub::m()"],
        &files,
        None,
    );
}

// ---------------------------------------------------------------------------
// Fix round 3. The class: the destination of a block rename is checked against
// less than every way a name can come to mean something else in some observer
// (macros, block-scope declarations, untouched inline declarations, refusals no
// keep contests).

const G: &str = "namespace legacy {\ninline int f() { return 1; }\n}\n";

/// A macro named like a component `--to` writes. Until fix round 9 the rule was
/// refused `to_is_macro` when the macro was live at a renamed opening (a window
/// Slip computed: `macro_component_at`). From WP-193 package K1 the test is
/// membership in Kiln's preprocessing record with no liveness window
/// (`slip_kiln::openings::macro_clear`): every renamed opening refuses
/// `to_ambiguous` pinning its movers, and the pinned run edits nothing.
fn assert_to_is_macro(name: &str, lp: &Loop, component: &str) {
    let first = lp.refusals.first().cloned().unwrap_or_default();
    assert!(
        first.iter().any(|l| l.starts_with("refuse(to_ambiguous) ")),
        "{name} (`{component}`): {:?} {:?}",
        lp.end,
        lp.refusals
    );
    assert_eq!(lp.end, End::Converged, "{name}: {:?}", lp.refusals);
    let last = lp.last.as_ref().unwrap();
    assert!(last.edit_set.as_ref().is_none_or(|s| s.edits.is_empty()), "{name}: edited");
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
    // A later component of `--to`, and both (WP-193 package K1: such a `--to` is
    // refused at the rule).
    for (tag, a) in [
        ("wc1-v2", format!("#define v2 v3\n{G}")),
        ("wc1-both", format!("#define v2 v3\n#define acme x\n{G}")),
    ] {
        let lp = probe(tag, &multi(), "", &[("a.cpp", &a)], None);
        assert_to_tail(tag, &lp);
    }
}

#[test]
fn wc1_macros_that_do_not_expand_in_the_renamed_opening_rename() {
    // WP-193 package K1 re-blesses the first three and `-D` then `-U`: a macro
    // definition of the name anywhere in Kiln's record refuses, with no liveness
    // window (an over-refusal the revisit accepts). A definition in a group no
    // observer takes is not in the record, and the run renames.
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
        if *tag != "cfg-skipped" {
            assert_to_is_macro(&name, &lp, "acme");
            continue;
        }
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "a.cpp").contains("namespace acme {\ninline int f()"), "{name}");
    }
    // `-D` then `-U`: not defined at the opening, but defined in the record.
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-Dacme=other", "-Uacme"])];
    let lp = probe("wc1-ok-cmdline-undef", &rule(), "", &[("a.cpp", G)], Some(obs));
    assert_to_is_macro("wc1-ok-cmdline-undef", &lp, "acme");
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
    // WP-193 package K1: the rule was refused `to_not_namespace` (`what`, from
    // the destination emulator's model of block-scope declarations); predicate (b)
    // refuses every declaration named `acme`, wherever it is (`to_ambiguous`).
    // The friend in a local class is in Kiln's global table (an entry found by
    // argument-dependent lookup only), so predicate (a) refuses the rule there
    // (`to_not_namespace`), the fix-round-3 answer.
    for (tag, decl, what) in cases {
        let name = format!("wc2-{tag}");
        let a = format!("{decl}{G}");
        let files = [("a.cpp", a.as_str())];
        if *tag == "friend-in-local-class" {
            assert_to_not_namespace(&name, &rule(), &files, "`acme` is a friend function");
            continue;
        }
        let lp = probe(&name, &rule(), "", &files, None);
        assert_ambiguous_kept(&format!("{name} ({what})"), &lp, &files, None);
    }
    // A later component of `--to`, in its prefix namespace: refused at the rule.
    let a = format!("namespace acme {{\ninline void g() {{ extern int v2; }}\n}}\n{G}");
    let lp = probe("wc2-component", &multi(), "", &[("a.cpp", &a)], None);
    assert_to_tail("wc2-component", &lp);
    // In a member function.
    let a = format!("struct S {{ void m() {{ extern int acme; }} }};\n{G}");
    let files = [("a.cpp", a.as_str())];
    let lp = probe("wc2-method", &rule(), "", &files, None);
    assert_ambiguous_kept("wc2-method", &lp, &files, None);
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
    // WP-193 package K1 re-blesses all of them: predicate (b) refuses any
    // declaration named `acme` (`to_ambiguous`), wherever its scope; the pinned run
    // keeps (an over-refusal the revisit accepts: a fresh root name names nothing).
    for (tag, decl) in cases {
        let name = format!("wc2-ok-{tag}");
        let a = format!("{decl}{G}");
        let files = [("a.cpp", a.as_str())];
        let lp = probe(&name, &rule(), "", &files, None);
        assert_ambiguous_kept(&name, &lp, &files, None);
    }
}

#[test]
fn wc3_nested_opening_is_pinned_across_observers_and_converges() {
    // Until fix round 9 these ran `--to acme::v2` and refused `nested_opening`
    // (with fix round 7's `inline_mismatch`) at an opening written with an
    // attribute or with `inline` in one observer. WP-193 package K1 refuses such a
    // `--to` at the rule; under `--to acme` the same openings rename, the rename
    // editing only the name token (the attribute and the macro stay as written).
    let attr = concat!(
        "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\n#ifndef X\ninline int f() { return 1; }\n#endif\n}\n",
    );
    let attr_km = concat!(
        "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\ninline int k() { return 1; }\n",
        "#ifndef X\ninline int m() { return 2; }\n#endif\n}\n",
    );
    let inl_km = concat!(
        "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n",
        "INL namespace legacy {\ninline int k() { return 1; }\n",
        "#ifndef X\ninline int m() { return 2; }\n#endif\n}\n",
    );
    let inline_only_m = concat!(
        "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n",
        "INL namespace legacy {\n#ifndef X\ninline int m() { return 2; }\n#endif\n}\n",
    );
    let header = concat!(
        "#ifdef X\n#define ATTR [[deprecated]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\n#ifndef X\n#include \"body.h\"\n#endif\n}\n",
    );
    let body = "inline int m() { return 2; }\n";
    let orders: [&[(&str, &[&str])]; 2] =
        [&[("a.cpp", &["-DX"]), ("a.cpp", &[])], &[("a.cpp", &[]), ("a.cpp", &["-DX"])]];
    for (i, o) in orders.iter().enumerate() {
        for (tag, a) in [
            ("attr", attr),
            ("local-pins", attr_km),
            ("inline-config", inl_km),
            ("inline-config-no-member", inline_only_m),
            ("movers-in-unincluded-header", header),
        ] {
            let files = [("body.h", body), ("a.cpp", a)];
            let name = format!("wc3-{tag}-{i}");
            let lp = probe(&name, &multi(), "", &files, Some(o));
            assert_to_tail(&name, &lp);
            let name = format!("wc3-{tag}-single-{i}");
            let lp = probe(&name, &rule(), "", &files, Some(o));
            if tag.starts_with("inline-config") {
                // Package K2, an over-refusal: `INL` expands to `inline` in one
                // observer and to nothing in the other, so their openings start at
                // 6:1 and 6:5; each lexes the other's offset without recording an
                // opening there, and the guard refuses (`include_split`). Kept whole.
                assert!(
                    !lp.refusals[0].is_empty()
                        && lp.refusals[0]
                            .iter()
                            .all(|r| r.starts_with("refuse(include_split) a.cpp:6:")),
                    "{name}: {:?}",
                    lp.refusals
                );
                assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "{name}");
                assert_eq!(post(&lp, "a.cpp"), a, "{name}");
                continue;
            }
            assert_converged(&name, &lp, Some(o));
            assert_eq!(lp.rounds, 1, "{name}");
            assert_eq!(post(&lp, "a.cpp"), a.replace(" legacy {", " acme {"), "{name}");
        }
    }
}

#[test]
fn wc3_attribute_variants() {
    // Until fix round 9 these ran `--to acme::v2` and refused `nested_opening`.
    // WP-193 package K1 refuses such a `--to` at the rule; under `--to acme` an
    // attributed opening renames by its name token alone, so the attribute stays
    // as written and the image compiles (the header lexer that read these
    // attributes, `header_has_foreign_tokens`, is gone).
    let vis = concat!(
        "#ifdef X\n#define ATTR [[gnu::visibility(\"default\")]]\n#else\n#define ATTR\n#endif\n",
        "namespace ATTR legacy {\n#ifndef X\ninline int f() { return 1; }\n#endif\n}\n",
    );
    let orders: [&[(&str, &[&str])]; 2] =
        [&[("a.cpp", &["-DX"]), ("a.cpp", &[])], &[("a.cpp", &[]), ("a.cpp", &["-DX"])]];
    for (i, o) in orders.iter().enumerate() {
        let name = format!("wc3-visibility-{i}");
        let lp = probe(&name, &multi(), "", &[("a.cpp", vis)], Some(o));
        assert_to_tail(&name, &lp);
        let name = format!("wc3-visibility-single-{i}");
        let lp = probe(&name, &rule(), "", &[("a.cpp", vis)], Some(o));
        assert_converged(&name, &lp, Some(o));
        assert_eq!(post(&lp, "a.cpp"), vis.replace(" legacy {", " acme {"), "{name}");
    }
    // Alignment attributes in the opening: the GNU ones are accepted and ignored by
    // clang; `alignas` is ill-formed on a namespace (clang: "'alignas' attribute
    // only applies to variables, data members and tag types"). Kiln diagnoses it
    // from the 1.4.0 pin (Kiln WP-3831, a Kiln finding of WP-193 fix round 3), so
    // the single-component run stops at the observer's error, as clang would.
    for (tag, attr) in [
        ("gnu-aligned", "[[gnu::aligned(8)]]"),
        ("attribute", "__attribute__((aligned(8)))"),
        ("alignas", "alignas(8)"),
    ] {
        let name = format!("wc3-{tag}");
        let a = format!("namespace {attr} legacy {{\ninline int f() {{ return 1; }}\n}}\n");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], None);
        assert_to_tail(&name, &lp);
        let name = format!("wc3-{tag}-single");
        let lp = pin_loop(&name, &rule(), "", &[("a.cpp", &a)], None);
        if tag == "alignas" {
            assert!(
                matches!(&lp.end, End::FoldError(e) if e.contains("observer a.cpp has errors")
                    && e.contains("'alignas' attribute only applies")),
                "{name}: {:?}",
                lp.end
            );
            continue;
        }
        assert_eq!(lp.end, End::Converged, "{name}: {:?}", lp.refusals);
        assert_eq!(post(&lp, "a.cpp"), a.replace(" legacy {", " acme {"), "{name}");
        let (_compile_scratch, _compile_tree, compiled) =
            compile(&name, &lp.last.as_ref().unwrap().actual_post, None);
        compiled.unwrap();
    }
    // An inline root and an inline nested destination: refused at the rule.
    let dep = "#pragma once\nnamespace acme {\ninline namespace v2 {}\n}\n";
    let a = "#include \"dep/acme.h\"\ninline namespace legacy {\ninline int f() { return 1; }\n}\n";
    let lp = probe("wc3-inline-dest", &multi(), "", &[("dep/acme.h", dep), ("a.cpp", a)], None);
    assert_to_tail("wc3-inline-dest", &lp);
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
        // Package K2: `-DX` records the opening at `INL` (7:1) and lexes the other
        // observer's opening at `namespace` (7:5) without recording one there: the
        // guard refuses first (`include_split`), with the same pin.
        let refused = ["refuse(include_split) a.cpp:7:5 pin legacy::f()"];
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
    // (`inline_mismatch` from the reader of fix rounds 4 to 9, `inline_unknown`
    // from WP-193 package K1, `inline_mismatch` again from WP-298: Kiln records
    // the opening written without `inline`.)
    // WP-249 FR1 (MF-1): `u`'s `f()` reaches `legacy::f` through the inline root
    // it does not write, R4 `inline_view` until KR-5: pinned with `f`, then `pin
    // none` once `f` stays (the R4 keep of the first cut converged here).
    let lp = pin_loop("sf-c1-dep", &rule(), "", &files, None);
    let unknown = "refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()";
    let r4 = [("a.cpp:5:25", Some("legacy::f()"))];
    assert_refused_then_r4("sf-c1-dep", &lp, &[unknown], &r4, &files, None);

    // Declared inline only through a macro in the dependency.
    let dep = "#pragma once\n#define LEGACY_NS inline namespace legacy {}\nLEGACY_NS\n";
    let files = [("dep/legacy.h", dep), ("a.cpp", a)];
    let lp = pin_loop("sf-c1-dep-macro", &rule(), "", &files, None);
    assert_refused_then_r4("sf-c1-dep-macro", &lp, &[unknown], &r4, &files, None);

    // h.h's inline opening is kept (all its members stay); a.cpp's plain reopening
    // would be renamed.
    let h = "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n";
    let a = "#include \"h.h\"\nnamespace legacy {\ninline int m() { return 1; }\n}\ninline int u() { return m() + s(); }\n";
    let files = [("h.h", h), ("a.cpp", a)];
    let lp = pin_loop("sf-c1-kept", &rule(), "stay legacy::s()\n", &files, None);
    let unknown = "refuse(inline_mismatch) a.cpp:2:1 pin legacy::m()";
    // `m()` pins `m`; `s()` reaches the staying `s` the same way, nothing to pin.
    let r4 = [("a.cpp:5:25", Some("legacy::m()")), ("a.cpp:5:31", Some("none"))];
    assert_refused_then_r4("sf-c1-kept", &lp, &[unknown], &r4, &files, None);

    // Control: an inline reopening. Until fix round 9 the written `inline` one
    // renamed and the macro one refused (outside the reader's whitelist). From
    // WP-193 package K1 to WP-298 an extension of an inline entity was `Unknown`
    // however it was written (`kiln/written-inline`) and both refused
    // `inline_unknown` (an over-refusal). From WP-298 Kiln records `inline` on each
    // opening (`Ast::written_inline`, a macro's too): both rename in one round.
    for (tag, open) in [("inline", "inline namespace legacy"), ("macro", "INL namespace legacy")] {
        let name = format!("sf-c1-ok-{tag}");
        let a = format!(
            "#define INL inline\ninline namespace legacy {{\ninline int s() {{ return 0; }}\n}}\n{open} {{\ninline int m() {{ return 1; }}\n}}\n"
        );
        let lp = probe(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_converged(&name, &lp, None);
        assert_eq!(lp.refusals[0], BTreeSet::new(), "{name}");
        assert_eq!((lp.rounds, post(&lp, "a.cpp")), (1, a.replace("legacy", "acme")), "{name}");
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
    let (_plan_scratch, _plan_tree, plan) =
        plan_observer("sf-c2-consult", &[("a.cpp", &src)], "a.cpp", |_| {});
    let plan = plan.unwrap();
    assert_eq!(plan.consulted.keys.iter().filter(|k| **k == key).count(), 1);
    // A unit with no opening that needs rename does not consult it.
    let (_plan_scratch, _plan_tree, plan) = plan_observer(
        "sf-c2-no-consult",
        &[("a.cpp", "namespace other {\ninline int f() { return 1; }\n}\n")],
        "a.cpp",
        |_| {},
    );
    let plan = plan.unwrap();
    assert!(!plan.consulted.keys.contains(&key));
}

#[test]
fn wc3_a_local_nested_opening_the_basis_does_not_refuse_fails_closed() {
    // Until fix round 9: the basis lost the fold's `nested_opening` refusal, and the
    // plan had to refuse to rename an inline root to a multi-component tail. From
    // WP-193 package K1 the fold refuses such a `--to` at the rule (`to_tail`); a
    // plan run under it over a basis folded for `--to acme` (no fold refusal at
    // all) still refuses before reading the basis.
    let src = "inline namespace legacy {\ninline int f() { return 1; }\n}\n";
    for tag in ["wc3-fail-closed", "wc3-fail-closed-cleared"] {
        let (_err_scratch, _err_tree, err) =
            plan_observer_rules(tag, &rule(), &multi(), &[("a.cpp", src)], "a.cpp", |part| {
                if tag.ends_with("cleared") {
                    part.blocks[0].refusals.clear();
                }
            });
        let err = err.unwrap_err();
        assert!(
            err.contains("kiln/opening-header") && err.contains("writes 2 components"),
            "{tag}: {err}"
        );
    }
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
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with(name, &lp.last.as_ref().unwrap().actual_post, obs, &[]);
    compiled.unwrap();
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

/// WP-249 FR1 (MF-1): a name through the inline root that it does not write
/// refuses R4 `inline_view` until Kiln's KR-5 respell query (ledger row 111).
/// Each `r4` entry is a site and its pin in round 1 (`None`: not refused in round
/// 1, `Some("none")`: `pin none` from the start). Round 1 refuses
/// `kinds_sites_pins` and those `inline_view`s; the loop ends `pin none`
/// (`UNCURABLE_HERE`) there when one is `pin none`, else in round 2, once the pins
/// stay, at every `r4` site alone.
fn assert_r4_loop(name: &str, lp: &Loop, kinds_sites_pins: &[&str], r4: &[(&str, Option<&str>)]) {
    let mut first: BTreeSet<String> = kinds_sites_pins.iter().map(|s| (*s).to_owned()).collect();
    for (site, pin) in r4 {
        if let Some(pin) = pin {
            first.insert(format!("refuse(inline_view) {site} pin {pin}"));
        }
    }
    assert_eq!(lp.refusals[0], first, "{name}");
    if r4.iter().any(|(_, p)| *p == Some("none")) {
        assert_eq!((&lp.end, lp.rounds), (&End::PinNone, 1), "{name}: {:?}", lp.refusals);
        return;
    }
    let last: BTreeSet<String> =
        r4.iter().map(|(site, _)| format!("refuse(inline_view) {site} pin none")).collect();
    assert_eq!((&lp.end, lp.rounds), (&End::PinNone, 2), "{name}: {:?}", lp.refusals);
    assert_eq!(lp.refusals[1], last, "{name}");
}

/// [`assert_r4_loop`], then every listed file as written and the image compiling
/// (the R4 refusal edits nothing).
fn assert_refused_then_r4(
    name: &str,
    lp: &Loop,
    kinds_sites_pins: &[&str],
    r4: &[(&str, Option<&str>)],
    files: &[(&str, &str)],
    obs: Obs<'_>,
) {
    assert_r4_loop(name, lp, kinds_sites_pins, r4);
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
    // Names that the new namespace neither meets nor hides: renamed until fix
    // round 9. From WP-193 package K1 any declaration named `acme` refuses
    // (predicate (b), an over-refusal the revisit accepts), so only `none` renames.
    for (tag, dep) in [
        ("none", "#pragma once\n"),
        ("scoped-enumerator", "#pragma once\nenum class E { acme };\n"),
        ("member-of-another-namespace", "#pragma once\nnamespace z { extern int acme; }\n"),
    ] {
        let name = format!("wd1-ok-{tag}");
        let files = [("dep/x.h", dep), ("h.h", WD1_H), ("a.cpp", a)];
        let lp = pin_loop(&name, &r, "", &files, None);
        if tag != "none" {
            assert_refused_then_kept(&name, &lp, &refused, &files, None);
            continue;
        }
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "h.h").contains("namespace acme {\ninline int f()"), "{name}");
    }
    // A function in another namespace: argument-dependent lookup may find it, so
    // it refuses (fix round 6, WF1, the conservative form), although here no call
    // can (the rename compiles).
    let dep = "#pragma once\nnamespace z { int acme(); }\n";
    let files = [("dep/x.h", dep), ("h.h", WD1_H), ("a.cpp", a)];
    let lp = pin_loop("wd1-function-of-another-namespace", &r, "", &files, None);
    assert_refused_then_kept("wd1-function-of-another-namespace", &lp, &refused, &files, None);
    // The destination already declared there: the rename extends it.
    let hd = "#pragma once\ninline namespace outer {\nnamespace acme { inline int k() { return 3; } }\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n";
    let wd1_files = [("dep/x.h", "#pragma once\n"), ("h.h", hd), ("a.cpp", a)];
    let lp = pin_loop("wd1-ok-declared", &r, "", &wd1_files, None);
    assert_converged("wd1-ok-declared", &lp, None);
    // WP-223 Part 2: populated owned pre-existing destination inside `inline namespace outer`
    // verifies through `slip verify` (`--owned` + `enumerate`).
    assert_verified(
        "wd1-ok-declared",
        verify_rule("wd1-ok-declared", &r, &wd1_files, &lp.last.as_ref().unwrap().actual_post),
    );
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
    // Deviation 4's route + WP-234 (HRo hold): read-only `dep/use.h` calls `b()` unqualified
    // through the inline root, so `S4Adl` keeps `legacy::b()` in Round 1 (`k.h` is AllStayers);
    // `h.h` refuses `inline_mismatch` pinning `legacy::a()` (`inline_unknown` from
    // WP-193 package K1 to WP-298): `k.h` is written without `inline`.
    let files = [("h.h", h), ("k.h", k), ("dep/use.h", use_), ("a.cpp", m)];
    let lp = pin_loop("wd2-renamed-away", &rule(), "", &files, None);
    assert_refused_then_kept(
        "wd2-renamed-away",
        &lp,
        &["refuse(inline_mismatch) h.h:2:1 pin legacy::a()"],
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
    // `b()` stays via `S4Adl` (read-only `dep/use.h`), so `k.h` is AllStayers in both TUs;
    // `h.h` refuses `inline_mismatch`.
    assert_refused_then_kept(
        "wd2-one-tu",
        &lp,
        &["refuse(inline_mismatch) h.h:2:1 pin legacy::a()"],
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
        &["refuse(inline_mismatch) a.cpp:1:1 pin legacy::a()"],
        &files,
        None,
    );
    // Control: the staying reopening is written `inline` too. Until fix round 9 the
    // inline opening renamed; from WP-193 package K1 to WP-298 the reopening was an
    // extension of an inline entity (`Unknown` however written), so the inline
    // opening refused `inline_unknown` too (an over-refusal). From WP-298 Kiln
    // records both written `inline`: `h.h` renames in one round, `k.h` stays, and
    // `acme` and `legacy` are both inline.
    let k2 = "#pragma once\ninline namespace legacy {\ninline int b() { return 2; }\n}\n";
    let files = [("h.h", h), ("k.h", k2), ("dep/use.h", use_), ("a.cpp", m)];
    let lp = pin_loop("wd2-both-inline", &rule(), "stay legacy::b()\n", &files, None);
    assert_converged("wd2-both-inline", &lp, None);
    assert_eq!((lp.rounds, &lp.refusals[0]), (1, &BTreeSet::new()), "wd2-both-inline");
    assert_eq!(post(&lp, "h.h"), h.replace("legacy", "acme"));
    assert_eq!(post(&lp, "k.h"), k2);
}

#[test]
fn wd3_any_macro_in_the_opening_s_header_forbids_the_multi_component_tail() {
    // Until fix round 9 these ran `--to acme::v2`: an attribute or a macro in the
    // header refused `nested_opening` (and fix round 7's `inline_mismatch`). WP-193
    // package K1 refuses such a `--to` at the rule; under `--to acme` the rename
    // edits only the name token, so every header renames and compiles.
    let attrs = [
        ("dep", "[[deprecated]]"),
        ("vis", "[[gnu::visibility(\"default\")]]"),
        ("gnuattr", "__attribute__((visibility(\"default\")))"),
        ("abi", "[[gnu::abi_tag(\"x\")]]"),
        ("empty", "[[]]"),
        ("using", "[[using gnu: visibility(\"default\")]]"),
        ("unknown", "[[vendor::thing]]"),
    ];
    for (t, at) in attrs {
        let cond = format!("#ifdef X\n#define ATTR {at}\n#else\n#define ATTR\n#endif\n");
        let shapes = [
            ("direct", format!("namespace {at} legacy {{\ninline int f() {{ return 1; }}\n}}\n")),
            (
                "macro-all",
                format!(
                    "#define ATTR {at}\nnamespace ATTR legacy {{\ninline int f() {{ return 1; }}\n}}\n"
                ),
            ),
            (
                "macro-one",
                format!("{cond}namespace ATTR legacy {{\ninline int f() {{ return 1; }}\n}}\n"),
            ),
            (
                "attr-local",
                format!(
                    "{cond}namespace ATTR legacy {{\ninline int k() {{ return 1; }}\n#ifndef X\ninline int m() {{ return 2; }}\n#endif\n}}\n"
                ),
            ),
        ];
        for (shape, a) in shapes {
            for (i, obs) in both_orders(&["-DX"], &[]).iter().enumerate() {
                let name = format!("wd3-{shape}-{t}-o{i}");
                let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], Some(obs));
                assert_to_tail(&name, &lp);
                let name = format!("wd3-{shape}-{t}-single-o{i}");
                let lp = pin_loop(&name, &rule(), "", &[("a.cpp", &a)], Some(obs));
                assert_converged(&name, &lp, Some(obs));
                assert_eq!(lp.rounds, 1, "{name}");
                assert_eq!(post(&lp, "a.cpp"), a.replace(" legacy {", " acme {"), "{name}");
            }
        }
    }
}

#[test]
fn wd3_variants_pragma_function_like_and_empty_macros() {
    // As above: refused at the rule under `--to acme::v2` (WP-193 package K1);
    // renamed by the name token alone under `--to acme`, with the comment kept.
    for (t, pre, hdr, renamed) in [
        (
            "pragma",
            "",
            "namespace _Pragma(\"GCC diagnostic ignored \\\"-Wunused\\\"\") legacy {",
            "namespace _Pragma(\"GCC diagnostic ignored \\\"-Wunused\\\"\") acme {",
        ),
        (
            "fn-macro-attr",
            "#define VIS(x) __attribute__((visibility(x)))\n",
            "namespace VIS(\"default\") legacy {",
            "namespace VIS(\"default\") acme {",
        ),
        (
            "empty-macro",
            "#define NOTHING\n",
            "namespace NOTHING legacy {",
            "namespace NOTHING acme {",
        ),
        (
            "empty-fn-macro",
            "#define NOTHING()\n",
            "namespace NOTHING() legacy {",
            "namespace NOTHING() acme {",
        ),
        (
            "nested-form",
            "#define NOTHING\n",
            "namespace NOTHING legacy::inner {",
            "namespace NOTHING acme::inner {",
        ),
        ("comment", "", "namespace /* [[x]] */ legacy {", "namespace /* [[x]] */ acme {"),
        ("plain", "", "namespace legacy {", "namespace acme {"),
    ] {
        let name = format!("wd3-v-{t}");
        let a = format!("{pre}{hdr}\ninline int f() {{ return 1; }}\n}}\n");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], None);
        assert_to_tail(&name, &lp);
        let name = format!("wd3-v-{t}-single");
        let lp = pin_loop(&name, &rule(), "", &[("a.cpp", &a)], None);
        assert_converged(&name, &lp, None);
        assert_eq!(lp.rounds, 1, "{name}");
        assert_eq!(post(&lp, "a.cpp"), a.replace(hdr, renamed), "{name}");
    }
}

const INL: &str = "#ifdef X\n#define INL inline\n#else\n#define INL\n#endif\n";

#[test]
fn wd4_readings_of_one_opening_share_its_close_brace_and_its_pins() {
    // Until fix round 9 these ran `--to acme::v2` and refused `nested_opening` at
    // each reading of the opening. WP-193 package K1 refuses such a `--to` at the
    // rule; under `--to acme` the readings (an inline entity in one observer, a
    // non-inline one in the other) all rename the one name token.
    let a = format!(
        "{INL}INL namespace legacy {{\n#ifndef X\ninline int m() {{ return 2; }}\n#endif\n}}\n"
    );
    for (i, obs) in both_orders(&["-DX"], &[]).iter().enumerate() {
        let name = format!("wd4-inl-only-plain-o{i}");
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", &a)], Some(obs));
        assert_to_tail(&name, &lp);
        let name = format!("wd4-inl-only-plain-single-o{i}");
        let lp = probe(&name, &rule(), "", &[("a.cpp", &a)], Some(obs));
        assert_eq!(lp.end, End::Converged, "{name}: {:?}", lp.refusals);
    }
    let h = format!(
        "#pragma once\n{INL}INL namespace legacy {{\n#ifndef X\ninline int m() {{ return 2; }}\n#endif\n}}\n"
    );
    let files =
        [("h.h", h.as_str()), ("a.cpp", "#include \"h.h\"\n"), ("b.cpp", "#include \"h.h\"\n")];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DX"]), ("b.cpp", &[])];
    let lp = pin_loop("wd4-inl-two-tus", &multi(), "", &files, Some(obs));
    assert_to_tail("wd4-inl-two-tus", &lp);
    let lp = probe("wd4-inl-two-tus-single", &rule(), "", &files, Some(obs));
    assert_eq!(lp.end, End::Converged, "wd4-inl-two-tus-single: {:?}", lp.refusals);
    // Three readings of one opening (two stacked macros), in every observer order.
    let a = "#ifdef X\n#define I1 inline\n#else\n#define I1\n#endif\n#ifdef Y\n#define I2 inline\n#else\n#define I2\n#endif\nI1 I2 namespace legacy {\ninline int k() { return 1; }\n#ifndef X\ninline int m() { return 2; }\n#endif\n#ifndef Y\ninline int n() { return 3; }\n#endif\n}\n";
    let flags: [&[&str]; 3] = [&["-DX"], &["-DY"], &[]];
    let mut finals = BTreeSet::new();
    for (i, order) in
        [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]].iter().enumerate()
    {
        let name = format!("wd4-inl-stack-o{i}");
        let obs: Vec<(&str, &[&str])> = order.iter().map(|&j| ("a.cpp", flags[j])).collect();
        let lp = pin_loop(&name, &multi(), "", &[("a.cpp", a)], Some(&obs));
        assert_to_tail(&name, &lp);
        let name = format!("wd4-inl-stack-single-o{i}");
        let lp = probe(&name, &rule(), "", &[("a.cpp", a)], Some(&obs));
        assert_eq!(lp.end, End::Converged, "{name}: {:?}", lp.refusals);
        finals.insert((lp.rounds, lp.policy.clone(), post(&lp, "a.cpp")));
    }
    assert_eq!(finals.len(), 1, "the observer order changed the outcome: {finals:?}");
}

/// The fixtures whose run renders a refusal with `pin none`, each with the reason
/// no stay set cures it (WD4's invariant). A `pin none` line absent from this
/// table fails [`wd4_every_empty_pin_set_names_why_no_stay_cures_it`].
const UNCURABLE: &[(&str, &str, &str)] = &[];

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
    // WP-220 fix round 4 (Part B, design 220r2 §4): the using-shadow is a member
    // unit at the declaration's span, so the pin set holds two keys with one display.
    // WP-220 fix round 4 (Part B, design 220r2 §4): the using-shadow is a member unit
    // at the declaration's span, tied to it, so the fold's pin set holds two keys with
    // one display. (`inline_mismatch` pins the plan's own mover list, which names the
    // using-declaration only: see `sf_d1_...`.)
    ("using-decl", "using ::dep_ns::g;\n", Some("legacy::g, legacy::g")),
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
    // SF-K1 (fix round 5): displays with a `*` outside a parameter list.
    (
        "class-partial-spec",
        "template <class T> struct PS {};\ntemplate <class T> struct PS<T *> {};\n",
        Some("legacy::PS, legacy::PS<type-parameter-0-0 *>"),
    ),
    (
        "var-partial-spec",
        "template <class T> constexpr int VP = 0;\ntemplate <class T> constexpr int VP<T *> = 1;\n",
        Some("legacy::VP, legacy::VP<type-parameter-0-0 *>"),
    ),
    (
        "operator-star-template",
        "struct OS {};\ntemplate <class T> int operator*(OS, T) { return 0; }\n",
        Some("legacy::OS, legacy::operator*"),
    ),
    (
        "operator-arrow-star-template",
        "struct OA {};\ntemplate <class T> int operator->*(OA, T) { return 0; }\n",
        Some("legacy::OA, legacy::operator->*"),
    ),
];

/// The dependency [`UNITS`] name.
/// (WP-193 package K1: with a non-inline destination `acme`, which refuses an
/// inline root `inline_mismatch`.)
const UNITS_DEP: &str = "#pragma once\nnamespace dep_ns { inline int g() { return 0; } enum DE { d0 }; }\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\nnamespace acme {}\n";

#[test]
fn sf_d1_every_rendered_pin_parses_back_as_a_stay_the_resolver_accepts() {
    // Two refusals that pin a block's movers: `inline_mismatch` (an inline root, a
    // non-inline destination; `nested_opening` under `--to acme::v2` until WP-193
    // package K1 refused that `--to` at the rule) and `macro_body` (an opening
    // spelled by a macro).
    // Round 2 stays every pin; a stay that names nothing fails the fold
    // (`PolicyNamesNothing`), so convergence with the block as written is the
    // round trip: rendered, parsed, resolved, and the unit kept.
    let dep = UNITS_DEP;
    for (t, u, pins) in UNITS {
        for (shape, r, open, close, kind) in [
            ("inline", rule(), "inline namespace legacy {\n", "}\n", "inline_mismatch"),
            ("macro", rule(), "DEP_BEGIN_NS\n", "DEP_END_NS\n", "macro_body"),
        ] {
            let name = format!("sf-d1-{shape}-{t}");
            let a = format!("#include \"dep/d.h\"\n{open}{u}{close}");
            let files = [("dep/d.h", dep), ("a.cpp", a.as_str())];
            let lp = pin_loop(&name, &r, "", &files, None);
            if let Some(p) = pins {
                // WP-220 fix round 4: `inline_mismatch` pins the plan's mover list
                // (`blocks.rs` `collect_block_movers`), where a using-shadow is no unit:
                // the using-declaration's pin keeps the shadow through the fold's tie.
                let p = if shape == "inline" && *t == "using-decl" { "legacy::g" } else { p };
                let refused = format!("refuse({kind}) a.cpp:2:1 pin {p}");
                assert_refused_then_kept(&name, &lp, &[refused.as_str()], &files, None);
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
            "legacy::(anonymous namespace)::an0()",
            "legacy::(anonymous namespace)::an0()",
        ),
        // SF-K1 (fix round 5): a `*` outside a parameter list, and a pin whose
        // parameter list holds `, `.
        (
            "pointer-member-spec",
            "struct Q { int m; };\ntemplate <class T> struct PM {};\ntemplate <> struct PM<int Q::*> {};\n",
            // Fix round 6 (N-F1): the `::` inside the template argument is no
            // qualifier, so the inline root's name is added.
            "legacy::Q, legacy::PM, legacy::PM<int Q::*>",
            "legacy::Q, legacy::PM, legacy::PM<int legacy::Q::*>",
        ),
        (
            "operator-star-assign",
            "struct OM {};\ninline OM &operator*=(OM &m, int) { return m; }\n",
            "legacy::OM, legacy::operator*=(OM &, int)",
            "legacy::OM, legacy::operator*=(legacy::OM &, int)",
        ),
    ] {
        for (shape, r, open, close, kind, p) in [
            (
                "inline",
                rule(),
                "inline namespace legacy {\n",
                "}\n",
                "inline_mismatch",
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
    // Once both stay, their blocks are mixed. Until WP-252 they were renamed whole
    // (N-D2), moving `L` and `caller` to `acme`; from WP-252 (H-F) round 2 refuses
    // `stay_not_honoured` at each, pinning `P` and `other`, and round 3 keeps every
    // file.
    let lp = pin_loop("sf-d1-alias-other-header", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(unkeyed_unit) x.h:2:1 pin legacy::L, legacy::caller()".to_owned()])
    );
    assert_eq!(
        lp.refusals[1],
        BTreeSet::from([
            "refuse(stay_not_honoured) a.h:3:1 pin legacy::P".to_owned(),
            "refuse(stay_not_honoured) c.cpp:2:1 pin legacy::other()".to_owned(),
        ])
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 3), "{MIXED}: {:?}", lp.refusals);
    for (f, text) in &files {
        assert_eq!(post(&lp, f), *text, "{f}");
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
        // (`inline_mismatch` from the reader until fix round 9, `inline_unknown`
        // from WP-193 package K1 to WP-298; Kiln records the opening plain.)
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
        // (WP-193 package K1: `to_ambiguous`, predicate (b); the rule was refused
        // `to_not_namespace` until fix round 9.)
        let name = format!("sf-d2-{tag}");
        let a = format!("{decl}{G}");
        let files = [("a.cpp", a.as_str())];
        let lp = pin_loop(&name, &rule(), "", &files, None);
        assert_ambiguous_kept(&format!("{name} ({what})"), &lp, &files, None);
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
    assert_refused_then_r4(
        "sf-d2-c20-inline-root",
        &lp,
        // (`inline_unknown` from WP-193 package K1 to WP-298; Kiln records the
        // opening plain.)
        &["refuse(inline_mismatch) a.cpp:2:1 pin outer::f()"],
        // WP-249 FR1: `outer::f()` passes the inline root unwritten (R4).
        &[("a.cpp:5:25", Some("outer::f()"))],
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
        // read that group: the block is `AllStayers`. From WP-193 package K3 the fold
        // refuses first: the readings' role rows differ in the entity's inline flag,
        // so `include_split` at the root, with the same pins (was `contested` at the
        // name, `a.cpp:5:11`).
        let name = format!("open1-sfc1-{i}");
        let lp = pin_loop(&name, &rule(), "", &files, Some(o));
        assert_refused_then_kept(
            &name,
            &lp,
            &["refuse(include_split) a.cpp:5:1 pin legacy::f()"],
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
        &["refuse(include_split) a.cpp:4:1 pin legacy::f(), legacy::g()"],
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
        &["refuse(include_split) a.cpp:5:1 pin legacy::f(), legacy::S"],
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
            // (WP-193 package K3: `include_split` at the root, as in OPEN-1 above.)
            let refused = format!("refuse(include_split) a.cpp:5:1 pin {p}");
            assert_refused_then_kept(&name, &lp, &[refused.as_str()], &files, Some(&o[0]));
        } else if *t == "using-enum" {
            // OPEN-3: `pin none` until WP-193 package K3; from K3 the fold's
            // `include_split` has no mover to pin, so the block keeps. Nothing is edited.
            assert_eq!(
                (&lp.end, lp.rounds, &lp.refusals[0]),
                (&End::Converged, 1, &BTreeSet::new()),
                "{name}"
            );
            assert_eq!(post(&lp, "a.cpp"), a, "{name}");
        } else {
            // A block-scope `extern` only: kept as in SF-D1, nothing to refuse.
            assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 1, a.clone()));
        }
    }
}

#[test]
fn open2_a_group_no_reading_read_still_makes_the_block_mixed() {
    // Every unit stays; the `#elif defined(Y)` group is read by no reading. Until
    // WP-252 that made the block `Mixed` (`09` §5.2) and it was renamed whole (N-D2),
    // moving every stayer. From WP-252 (D-skip) dispositions come from parsed
    // members only: the block is all stayers and kept (name kept: `docs/wp/WP-193.md`
    // cites it). With a reading of it, every group was read: nothing is edited.
    let a = "namespace legacy {\n#ifdef X\ninline int f() { return 1; }\n#elif defined(Y)\ninline int g() { return 2; }\n#else\ninline int h() { return 3; }\n#endif\n}\n";
    let files = [("a.cpp", a)];
    let two: [(&str, &[&str]); 2] = [("a.cpp", &["-DX"]), ("a.cpp", &[])];
    let lp = pin_loop("open2-unread", &rule(), "stay legacy::*\n", &files, Some(&two));
    assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 1, a.to_owned()));
    image_compiles("open2-unread", &lp, Some(&two));
    let three: [(&str, &[&str]); 3] = [("a.cpp", &["-DX"]), ("a.cpp", &["-DY"]), ("a.cpp", &[])];
    let lp = pin_loop("open2-read", &rule(), "stay legacy::*\n", &files, Some(&three));
    assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 1, a.to_owned()));
}

// ---------------------------------------------------------------------------
// WP-193 fix round 5: names a using-directive brings to where a new prefix of
// `--to` is declared (WE1, WE2), the destination declared only after the first
// renamed opening, the uncurable shape of SF-E1 and SF-K1's displays
// (`docs/wp/WP-193.md` "Fix round 5").

/// The image of the rename with no refusal: `from` replaced by `to` in every file
/// not under `dep/`. Test scaffolding for the clang proof only.
fn naive_rename(files: &[(&str, &str)], from: &str, to: &str) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .map(|(p, t)| {
            let t = if p.starts_with("dep/") { (*t).to_owned() } else { t.replace(from, to) };
            ((*p).to_owned(), t.into_bytes())
        })
        .collect()
}

/// The pre-image compiles and the rename with no refusal does not: a
/// `static_assert` on the value a use reads fails, or the use is ambiguous.
fn rename_changes_meaning(name: &str, files: &[(&str, &str)], obs: Obs<'_>, to: &str) {
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with(&format!("{name}-pre"), &pre, obs, &[]);
    compiled.unwrap();
    let naive = naive_rename(files, "namespace legacy {", to);
    let (_err_scratch, _err_tree, err) = compile_with(&format!("{name}-naive"), &naive, obs, &[]);
    let err = err.unwrap_err();
    assert!(
        err.contains("static assertion failed") || err.contains("is ambiguous"),
        "{name}: {err}"
    );
}

/// `legacy` holding one `constexpr` function, as the reviewer's WE probes have it.
const LG: &str = "namespace legacy {\nconstexpr int g() { return 2; }\n}\n";
/// A class named like the destination in an unrelated namespace.
const OTHER_ACME: &str =
    "namespace other { struct acme { static constexpr int g() { return 1; } }; }\n";

/// Round 1 refuses `to_ambiguous` at `site` pinning `pin`, round 2 keeps the
/// pre-image, and the rename with no refusal would have changed meaning.
fn assert_we(
    name: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    site: &str,
    pin: &str,
) {
    let to = if r.to.len() > r.from.len() { "namespace acme::v2 {" } else { "namespace acme {" };
    rename_changes_meaning(name, files, obs, to);
    let lp = pin_loop(name, r, "", files, obs);
    let refused = format!("refuse(to_ambiguous) {site} pin {pin}");
    assert_refused_then_kept(name, &lp, &[refused.as_str()], files, obs);
}

#[test]
fn we1_a_using_directive_that_brings_a_name_like_the_root_s_destination_refuses() {
    let g = "legacy::g()";
    // `we1-root-dep-before-owned-use`: a dependency's directive at file scope, before
    // the block; the owned use after it reads `::acme::g()` (qualified lookup follows
    // the global namespace's directives while it declares no `acme`).
    let dep = format!("#pragma once\n{OTHER_ACME}using namespace other;\n");
    let a = format!(
        "#include \"dep/o.h\"\n{LG}constexpr int v() {{ return ::acme::g(); }}\nstatic_assert(v() == 1);\n"
    );
    assert_we(
        "we1-root-dep-before-owned-use",
        &rule(),
        &[("dep/o.h", &dep), ("a.cpp", &a)],
        None,
        "a.cpp:2:1",
        g,
    );
    // `we1-root-qualified-silent`: the directive and the use after the block.
    let dep = format!(
        "#pragma once\n{OTHER_ACME}using namespace other;\nconstexpr int u() {{ return ::acme::g(); }}\nstatic_assert(u() == 1);\n"
    );
    let a = format!("{LG}#include \"dep/o.h\"\n");
    assert_we(
        "we1-root-qualified-silent",
        &rule(),
        &[("dep/o.h", &dep), ("a.cpp", &a)],
        None,
        "a.cpp:1:1",
        g,
    );
    // `we1-root-unqualified`: `acme::g()` unqualified, ambiguous after the rename.
    let dep = format!(
        "#pragma once\n{OTHER_ACME}using namespace other;\nconstexpr int u() {{ return acme::g(); }}\nstatic_assert(u() == 1);\n"
    );
    assert_we(
        "we1-root-unqualified",
        &rule(),
        &[("dep/o.h", &dep), ("a.cpp", &a)],
        None,
        "a.cpp:1:1",
        g,
    );
    // `we1-root-ns-in-user-ns`: a namespace `other::acme`, the directive in a user
    // namespace (the exact rule would depend on every use from inside one).
    let dep = "#pragma once\nnamespace other { namespace acme { constexpr int g() { return 1; } } }\nnamespace user { using namespace other; constexpr int u() { return acme::g(); } static_assert(u() == 1); }\n";
    assert_we(
        "we1-root-ns-in-user-ns",
        &rule(),
        &[("dep/o.h", dep), ("a.cpp", &a)],
        None,
        "a.cpp:1:1",
        g,
    );
    // `e3-root-owned-using-dir-after`: the directive in owned code after the block.
    let dep = format!("#pragma once\n{OTHER_ACME}");
    let a2 = format!(
        "#include \"dep/o.h\"\n{LG}using namespace other;\nconstexpr int v() {{ return acme::g(); }}\nstatic_assert(v() == 1);\n"
    );
    assert_we(
        "e3-root-owned-using-dir-after",
        &rule(),
        &[("dep/o.h", &dep), ("a.cpp", &a2)],
        None,
        "a.cpp:2:1",
        g,
    );
    // `e3-root-using-dir-*`: the dependency's uses come before the block, so the
    // rename would compile; the conservative rule refuses them all the same.
    let a3 = format!("#include \"dep/o.h\"\n{LG}");
    for (t, dep) in [
        ("struct", format!("#pragma once\n{OTHER_ACME}using namespace other;\nconstexpr int u() {{ return acme::g(); }}\n")),
        ("ns", "#pragma once\nnamespace other { namespace acme { constexpr int g() { return 1; } } }\nusing namespace other;\nconstexpr int u() { return acme::g(); }\n".to_owned()),
        ("ns-transitive", "#pragma once\nnamespace o2 { namespace acme { constexpr int g() { return 1; } } }\nnamespace other { using namespace o2; }\nusing namespace other;\nconstexpr int u() { return acme::g(); }\n".to_owned()),
    ] {
        let name = format!("e3-root-using-dir-{t}");
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a3.as_str())];
        let lp = pin_loop(&name, &rule(), "", &files, None);
        let refused = format!("refuse(to_ambiguous) a.cpp:2:1 pin {g}");
        assert_refused_then_kept(&name, &lp, &[refused.as_str()], &files, None);
    }
}

#[test]
fn we2_a_using_directive_in_a_prefix_scope_of_to_refuses() {
    // `we2-multi-parent-directive-silent`: `--to acme::v2`, `acme` existing with a
    // directive that brings `detail::v2`; `acme::v2::g()` after the block.
    let dep = "#pragma once\nnamespace acme { namespace detail { struct v2 { static constexpr int g() { return 1; } }; } using namespace detail; }\n";
    let use_ =
        "#pragma once\nconstexpr int u() { return acme::v2::g(); }\nstatic_assert(u() == 1);\n";
    let a = format!("#include \"dep/o.h\"\n{LG}#include \"dep/use.h\"\n");
    let files = [("dep/o.h", dep), ("dep/use.h", use_), ("a.cpp", a.as_str())];
    // (WP-193 package K1: such a `--to` is refused at the rule.)
    rename_changes_meaning(
        "we2-multi-parent-directive-silent",
        &files,
        None,
        "namespace acme::v2 {",
    );
    let lp = pin_loop("we2-multi-parent-directive-silent", &multi(), "", &files, None);
    assert_to_tail("we2-multi-parent-directive-silent", &lp);
    // `we2-inline-parent-directive-silent` and `we2-plain-parent-directive-silent`:
    // `outer::legacy` to `outer::acme`, `outer` holding `using namespace z;`.
    let r = rr("outer::legacy", "outer::acme");
    let a = "#include \"h.h\"\n#include \"dep/o.h\"\n";
    for (t, inl, pin) in [("inline", "inline ", "legacy::g()"), ("plain", "", "outer::legacy::g()")]
    {
        let h = format!(
            "#pragma once\n{inl}namespace outer {{\nnamespace legacy {{\nconstexpr int g() {{ return 2; }}\n}}\n}}\n"
        );
        let dep = format!(
            "#pragma once\nnamespace z {{ namespace acme {{ constexpr int g() {{ return 1; }} }} }}\n{inl}namespace outer {{ using namespace z; }}\nconstexpr int u() {{ return outer::acme::g(); }}\nstatic_assert(u() == 1);\n"
        );
        let files = [("h.h", h.as_str()), ("dep/o.h", dep.as_str()), ("a.cpp", a)];
        assert_we(&format!("we2-{t}-parent-directive-silent"), &r, &files, None, "h.h:3:1", pin);
    }
    // `e3-inline-parent-using-dir`: the same, the use unqualified through the inline parent.
    let h = "#pragma once\ninline namespace outer {\nnamespace legacy {\nconstexpr int g() { return 2; }\n}\n}\n";
    let dep = "#pragma once\nnamespace z { namespace acme { constexpr int g() { return 1; } } }\nnamespace outer { using namespace z; }\nconstexpr int u() { return outer::acme::g(); }\nstatic_assert(u() == 1);\n";
    let files = [("h.h", h), ("dep/o.h", dep), ("a.cpp", a)];
    assert_we("e3-inline-parent-using-dir", &r, &files, None, "h.h:3:1", "legacy::g()");
    // Control: FR4's direction (a directive nominating the parent) still refuses.
    let hp = "#pragma once\nnamespace outer {\nnamespace legacy {\nconstexpr int g() { return 2; }\n}\n}\n";
    let dep = "#pragma once\nnamespace acme { constexpr int g() { return 1; } }\nusing namespace outer;\nconstexpr int u() { return acme::g(); }\n";
    let files = [("h.h", hp), ("dep/o.h", dep), ("a.cpp", a)];
    let lp = pin_loop("we2-control-nominates-parent", &r, "", &files, None);
    let refused = "refuse(to_ambiguous) h.h:3:1 pin outer::legacy::g()";
    assert_refused_then_kept("we2-control-nominates-parent", &lp, &[refused], &files, None);
}

#[test]
#[allow(clippy::too_many_lines, reason = "one table of directive variants, each a few lines")]
fn we_variants_scopes_chains_observers_and_order() {
    let g = "legacy::g()";
    let use_q = "constexpr int v() { return ::acme::g(); }\nstatic_assert(v() == 1);\n";
    let dep_other = format!("#pragma once\n{OTHER_ACME}");
    let after = |u: &str| format!("#include \"dep/o.h\"\n{LG}{u}");
    // Where the directive is: owned code before the block, an unrelated user
    // namespace, a block scope.
    let cases: Vec<(&str, String, String)> = vec![
        (
            "owned-before",
            dep_other.clone(),
            format!("#include \"dep/o.h\"\nusing namespace other;\n{LG}{use_q}"),
        ),
        (
            "user-ns",
            dep_other.clone(),
            after("namespace user { using namespace other; constexpr int v() { return acme::g(); } static_assert(v() == 1); }\n"),
        ),
        (
            "block-scope",
            dep_other.clone(),
            after("constexpr int v() { using namespace other; return acme::g(); }\nstatic_assert(v() == 1);\n"),
        ),
        // Chains: global to `o1` to `o2`; a chain of three ending in a user namespace;
        // through a namespace alias.
        (
            "transitive-2",
            "#pragma once\nnamespace o2 { struct acme { static constexpr int g() { return 1; } }; }\nnamespace o1 { using namespace o2; }\nusing namespace o1;\n".to_owned(),
            after(use_q),
        ),
        (
            "transitive-3-user",
            "#pragma once\nnamespace o3 { struct acme { static constexpr int g() { return 1; } }; }\nnamespace o2 { using namespace o3; }\nnamespace o1 { using namespace o2; }\n".to_owned(),
            after("namespace user { using namespace o1; constexpr int v() { return acme::g(); } static_assert(v() == 1); }\n"),
        ),
        (
            "alias",
            format!("#pragma once\n{OTHER_ACME}namespace oa = other;\nusing namespace oa;\n"),
            after(use_q),
        ),
        // The name in an inline or an unnamed namespace of the nominated one.
        (
            "inline-child",
            "#pragma once\nnamespace other { inline namespace v1 { struct acme { static constexpr int g() { return 1; } }; } }\nusing namespace other;\n".to_owned(),
            after(use_q),
        ),
        (
            "unnamed-child",
            "#pragma once\nnamespace other { namespace { struct acme { static constexpr int g() { return 1; } }; } }\nusing namespace other;\n".to_owned(),
            after(use_q),
        ),
        // The destination declared only after the block: no exemption.
        (
            "declared-after",
            format!("#pragma once\n{OTHER_ACME}using namespace other;\n{use_q}namespace acme {{ constexpr int k() {{ return 3; }} }}\n"),
            format!("{LG}#include \"dep/o.h\"\n"),
        ),
    ];
    for (t, dep, a) in &cases {
        let site = if a.starts_with("namespace legacy") {
            "a.cpp:1:1"
        } else if a.contains("using namespace other;\nnamespace legacy") {
            "a.cpp:3:1"
        } else {
            "a.cpp:2:1"
        };
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a.as_str())];
        assert_we(&format!("we-v-{t}"), &rule(), &files, None, site, g);
    }
    // The directive inside a group one observer skips, in both orders.
    let dep = format!("#pragma once\n{OTHER_ACME}#ifdef X\nusing namespace other;\n#endif\n");
    let a = format!("#include \"dep/o.h\"\n{LG}#ifdef X\n{use_q}#endif\n");
    let files = [("dep/o.h", dep.as_str()), ("a.cpp", a.as_str())];
    for (i, o) in both_orders(&["-DX"], &[]).iter().enumerate() {
        assert_we(&format!("we-v-skipped-{i}"), &rule(), &files, Some(o), "a.cpp:2:1", g);
    }
    // Prefix scopes under `outer` (plain and inline): the directive before the block,
    // at global scope with an unqualified use inside `outer`, and a chain in `outer`.
    let r = rr("outer::legacy", "outer::acme");
    let dz = "namespace z { namespace acme { constexpr int g() { return 1; } } }\n";
    for (t, inl, pin) in [("plain", "", "outer::legacy::g()"), ("inline", "inline ", "legacy::g()")]
    {
        let h = format!(
            "#pragma once\n{inl}namespace outer {{\nnamespace legacy {{\nconstexpr int g() {{ return 2; }}\n}}\n}}\n"
        );
        let dep = format!("#pragma once\n{dz}{inl}namespace outer {{ using namespace z; }}\n");
        let a = "#include \"dep/o.h\"\n#include \"h.h\"\nconstexpr int u2() { return outer::acme::g(); }\nstatic_assert(u2() == 1);\n";
        let files = [("h.h", h.as_str()), ("dep/o.h", dep.as_str()), ("a.cpp", a)];
        assert_we(&format!("we-v-{t}-parent-before"), &r, &files, None, "h.h:3:1", pin);
        let hu = format!(
            "#pragma once\n{inl}namespace outer {{\nnamespace legacy {{\nconstexpr int g() {{ return 2; }}\n}}\nconstexpr int u() {{ return acme::g(); }}\nstatic_assert(u() == 1);\n}}\n"
        );
        let dep = format!("#pragma once\n{dz}using namespace z;\n");
        let files = [
            ("h.h", hu.as_str()),
            ("dep/o.h", dep.as_str()),
            ("a.cpp", "#include \"dep/o.h\"\n#include \"h.h\"\n"),
        ];
        assert_we(&format!("we-v-global-into-{t}-parent"), &r, &files, None, "h.h:3:1", pin);
        let dep = format!(
            "#pragma once\n{dz}namespace y {{ using namespace z; }}\n{inl}namespace outer {{ using namespace y; }}\nconstexpr int u() {{ return outer::acme::g(); }}\nstatic_assert(u() == 1);\n"
        );
        let files = [
            ("h.h", h.as_str()),
            ("dep/o.h", dep.as_str()),
            ("a.cpp", "#include \"h.h\"\n#include \"dep/o.h\"\n"),
        ];
        assert_we(&format!("we-v-{t}-parent-transitive"), &r, &files, None, "h.h:3:1", pin);
    }
    // `--to acme::v2`: a global directive brings `d::v2`, which the new `acme::v2`
    // hides inside `acme`.
    let dep = "#pragma once\nnamespace d { struct v2 { static constexpr int g() { return 1; } }; }\nusing namespace d;\nnamespace acme { constexpr int u() { return v2::g(); } static_assert(u() == 1); }\n";
    let a = format!("{LG}#include \"dep/o.h\"\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    // (WP-193 package K1: such a `--to` is refused at the rule.)
    rename_changes_meaning("we-v-multi-global-hidden", &files, None, "namespace acme::v2 {");
    let lp = pin_loop("we-v-multi-global-hidden", &multi(), "", &files, None);
    assert_to_tail("we-v-multi-global-hidden", &lp);
    // Conservative: the destination declared before the block, so no use changes; the
    // directive still refuses (the rule asks for no use site).
    let dep = format!(
        "#pragma once\nnamespace acme {{ constexpr int k() {{ return 3; }} }}\n{OTHER_ACME}using namespace other;\n"
    );
    let a = format!(
        "#include \"dep/o.h\"\n{LG}constexpr int v() {{ return ::acme::k(); }}\nstatic_assert(v() == 3);\n"
    );
    let files = [("dep/o.h", dep.as_str()), ("a.cpp", a.as_str())];
    let lp = pin_loop("we-v-declared-before", &rule(), "", &files, None);
    assert_refused_then_kept(
        "we-v-declared-before",
        &lp,
        &["refuse(to_ambiguous) a.cpp:2:1 pin legacy::g()"],
        &files,
        None,
    );
    // Controls, renamed until fix round 9: a directive whose namespace declares no
    // `acme`, an `acme` no directive reaches, and one in a non-inline namespace of a
    // nominated one. From WP-193 package K1 the last two refuse (predicate (b): a
    // class named `acme`, wherever it is), an over-refusal the revisit accepts.
    for (t, dep) in [
        ("no-acme", "#pragma once\nnamespace other { struct acmex {}; }\nusing namespace other;\n".to_owned()),
        ("no-directive", dep_other.clone()),
        ("nested-not-reached", "#pragma once\nnamespace other { namespace sub { struct acme {}; } }\nusing namespace other;\n".to_owned()),
    ] {
        let name = format!("we-ok-{t}");
        let a = format!("#include \"dep/o.h\"\n{LG}");
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a.as_str())];
        let lp = pin_loop(&name, &rule(), "", &files, None);
        if t != "no-acme" {
            assert_ambiguous_kept(&name, &lp, &files, None);
            continue;
        }
        assert_converged(&name, &lp, None);
        assert!(post(&lp, "a.cpp").contains("namespace acme {\nconstexpr int g()"), "{name}");
    }
}

#[test]
fn we_order_a_destination_declared_after_the_first_renamed_opening_exempts_nothing() {
    // FR4's exemption ("the TU already declares `to[..k]`") held only when that
    // declaration comes first: a use between the renamed block and a later
    // declaration finds the new name (found with `::acme` through the inline
    // `outer`, or hiding it inside a plain `outer`).
    let r = rr("outer::legacy", "outer::acme");
    let dep = "#pragma once\nnamespace acme { constexpr int g() { return 1; } }\n";
    let h = "#pragma once\ninline namespace outer {\nnamespace legacy {\nconstexpr int g() { return 2; }\n}\n}\n";
    let o2 = "#pragma once\ninline namespace outer { namespace acme { constexpr int k() { return 3; } } }\n";
    let a = "#include \"dep/acme.h\"\n#include \"h.h\"\nconstexpr int u() { return acme::g(); }\nstatic_assert(u() == 1);\n#include \"dep/o2.h\"\n";
    let files = [("dep/acme.h", dep), ("h.h", h), ("dep/o2.h", o2), ("a.cpp", a)];
    assert_we("we-order-inline-parent", &r, &files, None, "h.h:3:1", "legacy::g()");
    let hh = "#pragma once\nnamespace outer {\nnamespace legacy {\nconstexpr int g() { return 2; }\n}\nconstexpr int u() { return acme::g(); }\nstatic_assert(u() == 1);\n}\n";
    let o3 =
        "#pragma once\nnamespace outer { namespace acme { constexpr int k() { return 3; } } }\n";
    let a = "#include \"dep/acme.h\"\n#include \"h.h\"\n#include \"dep/o3.h\"\n";
    let files = [("dep/acme.h", dep), ("h.h", hh), ("dep/o3.h", o3), ("a.cpp", a)];
    assert_we("we-order-hide", &r, &files, None, "h.h:3:1", "outer::legacy::g()");
    // Control: declared before the block, the rename extends it, until fix round 9.
    // From WP-193 package K1 the global `::acme` refuses (predicate (b)), and the
    // same without it renames.
    let a = "#include \"dep/acme.h\"\n#include \"dep/o2.h\"\n#include \"h.h\"\n";
    let files = [("dep/acme.h", dep), ("h.h", h), ("dep/o2.h", o2), ("a.cpp", a)];
    let lp = pin_loop("we-order-declared-before", &r, "", &files, None);
    let refused = ["refuse(to_ambiguous) h.h:3:1 pin legacy::g()"];
    assert_refused_then_kept("we-order-declared-before", &lp, &refused, &files, None);
    let a = "#include \"dep/o2.h\"\n#include \"h.h\"\n";
    let files = [("h.h", h), ("dep/o2.h", o2), ("a.cpp", a)];
    let lp = pin_loop("we-order-declared-before-alone", &r, "", &files, None);
    assert_converged("we-order-declared-before-alone", &lp, None);
    assert!(post(&lp, "h.h").contains("namespace acme {\nconstexpr int g()"));
    // Two openings around the late declaration: the exemption is judged at the
    // first one, not the last (the use between them already reads the new name).
    let h2 = "#pragma once\ninline namespace outer {\nnamespace legacy {\nconstexpr int k2() { return 5; }\n}\n}\n";
    let a = "#include \"dep/acme.h\"\n#include \"h.h\"\nconstexpr int u() { return acme::g(); }\nstatic_assert(u() == 1);\n#include \"dep/o2.h\"\n#include \"h2.h\"\n";
    let files = [("dep/acme.h", dep), ("h.h", h), ("dep/o2.h", o2), ("h2.h", h2), ("a.cpp", a)];
    rename_changes_meaning("we-order-two-openings", &files, None, "namespace acme {");
    let lp = pin_loop("we-order-two-openings", &r, "", &files, None);
    let refused = [
        "refuse(to_ambiguous) h.h:3:1 pin legacy::g()",
        "refuse(to_ambiguous) h2.h:3:1 pin legacy::k2()",
    ];
    assert_refused_then_kept("we-order-two-openings", &lp, &refused, &files, None);
}

#[test]
fn we_the_directive_s_refusal_is_a_consulted_block_decision_positive_or_negative() {
    // The directive is read by the extractor; its effect reaches the map as the
    // fold's `to_ambiguous` refusal in the block decision, which the map consults
    // for every opening whether or not it is refused (WP-175's negative lookups):
    // a basis change from one to the other remaps the observer.
    use slip_model::migrate::consult_block_key;
    // (WP-193 package K1: the refusal comes from the class `other::acme` itself,
    // predicate (b), with or without the directive; `without` has neither.)
    let with = format!("{OTHER_ACME}using namespace other;\n{LG}");
    let without = LG.to_owned();
    for (t, src, refused) in [("with", &with, true), ("without", &without, false)] {
        let mut seen = None;
        let (_plan_scratch, _plan_tree, plan) =
            plan_observer(&format!("we-consult-{t}"), &[("a.cpp", src)], "a.cpp", |part| {
                seen = Some((part.file.clone(), part.blocks[0].clone()));
            });
        let plan = plan.unwrap();
        let (file, block) = seen.expect("a.cpp has a basis part");
        assert_eq!(
            block.refusals.iter().any(|r| r.kind == BlockRefusalKind::ToAmbiguous),
            refused,
            "{t}: {block:?}"
        );
        assert!(
            plan.consulted.keys.contains(&consult_block_key(&file, block.open_offset)),
            "{t}: the block decision is consulted"
        );
    }
}

/// `e1-unread-sfc1`'s file: the keeping reading (`-DX`) sees the root inline and no
/// member; the other reads `f`; nobody reads `#ifdef NEVER`.
const SF_E1_A: &str = "#ifdef X\n#include \"dep/l.h\"\n#endif\nnamespace legacy {\n#ifndef X\ninline int f() { return 1; }\n#endif\n#ifdef NEVER\ninline int h() { return 3; }\n#endif\n}\n";

#[test]
fn sf_e1_an_unread_group_beside_a_keeping_reading_refuses_then_keeps() {
    // Until WP-193 package K3: round 1 pinned `f` (`contested`, OPEN-1); staying it
    // left the block `Mixed` (the unread group may hold a mover, `09` §5.2), so the
    // renaming reading still wrote the rename half with no subject and round 2 was
    // `pin none`, uncurable. From K3 the fold refuses first: the two readings' role
    // rows differ in the entity's inline flag, so `include_split` at the root
    // pinning `f`; once `f` stays the refusal pins nothing and the block keeps in
    // every reading. Nothing is edited either way.
    let files = [("dep/l.h", OPEN2_DEP), ("a.cpp", SF_E1_A)];
    for (i, o) in both_orders(&["-DX"], &[]).iter().enumerate() {
        let name = format!("sf-e1-unread-sfc1-{i}");
        let lp = pin_loop(&name, &rule(), "", &files, Some(o));
        let r1 = BTreeSet::from(["refuse(include_split) a.cpp:4:1 pin legacy::f()".to_owned()]);
        let r2 = BTreeSet::new();
        assert_eq!(
            (&lp.end, lp.rounds, &lp.refusals),
            (&End::Converged, 2, &vec![r1, r2]),
            "{name}"
        );
        assert_eq!(post(&lp, "a.cpp"), SF_E1_A, "{name}");
    }
    // Control: a third reading that reads the group (`-DNEVER`) makes the pin cure.
    let three: [(&str, &[&str]); 3] =
        [("a.cpp", &["-DX"]), ("a.cpp", &[]), ("a.cpp", &["-DNEVER"])];
    let lp = pin_loop("sf-e1-read-by-a-third", &rule(), "", &files, Some(&three));
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "{:?}", lp.refusals);
}

#[test]
fn open3_every_renaming_reading_with_no_unit_keeps_and_edits_nothing() {
    // Re-check e's five shapes (`e5-*`): the opening holds no unit in the reading
    // that renames it, inside the group the keeping reading (`-DX`, root inline)
    // skips, or in both readings. Each pre-image compiles in both readings. Until
    // WP-193 package K3 the loop ended `pin none` in round 1 (`contested`), with
    // nothing edited. From K3 the fold refuses first (`include_split`: the readings'
    // role rows differ in the entity's inline flag) with no mover to pin, so the
    // block keeps: the run converges in round 1 with nothing edited.
    let dep = "#pragma once\nnamespace d { enum E { e0 }; }\n";
    for (t, body) in [
        ("empty", ""),
        ("static-assert", "static_assert(true);\n"),
        ("using-directive", "using namespace d;\n"),
        ("using-enum", "using enum d::E;\n"),
        ("empty-decl", ";\n"),
    ] {
        let head = "#include \"dep/d.h\"\n#ifdef X\n#include \"dep/l.h\"\n#endif\n";
        for (w, a) in [
            ("group", format!("{head}namespace legacy {{\n#ifndef X\n{body}#endif\n}}\n")),
            ("both", format!("{head}namespace legacy {{\n{body}}}\n")),
        ] {
            let files = [("dep/d.h", dep), ("dep/l.h", OPEN2_DEP), ("a.cpp", a.as_str())];
            for (i, o) in both_orders(&["-DX"], &[]).iter().enumerate() {
                let name = format!("open3-{t}-{w}-{i}");
                let pre: BTreeMap<String, Vec<u8>> =
                    files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
                let (_compile_scratch, _compile_tree, compiled) =
                    compile_with(&format!("{name}-pre"), &pre, Some(o), &[]);
                compiled.unwrap();
                let lp = pin_loop(&name, &rule(), "", &files, Some(o));
                assert_eq!(
                    (&lp.end, lp.rounds, &lp.refusals[0]),
                    (&End::Converged, 1, &BTreeSet::new()),
                    "{name}"
                );
                assert_eq!(post(&lp, "a.cpp"), a, "{name}");
            }
        }
    }
}

#[test]
fn carried_to_wp_194_sf_e2_and_n_e1_record_today_s_behaviour() {
    // Known deviations carried to WP-194 (`docs/wp/WP-194.md` "Carried from WP-193
    // fix round 5"); WP-194 changes these expectations when it fixes them.
    let o = both_orders(&["-DX"], &[]);
    // SF-E2 (`e2-linkage-hidden`): the `#ifdef NEVER` group inside `extern "C++"` at
    // member level is not seen (`09` §5.2 deviation), so the block is all stayers
    // and kept whole.
    let a = "namespace legacy {\nextern \"C++\" {\ninline int s() { return 0; }\n#ifdef NEVER\ninline int hidden() { return 1; }\n#endif\n}\n}\n";
    let lp = pin_loop(
        "sf-e2-linkage-hidden",
        &rule(),
        "stay legacy::s()\n",
        &[("a.cpp", a)],
        Some(&o[0]),
    );
    assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 1, a.to_owned()));
    // Control (`e2-linkage-control`): the same group outside the linkage block is
    // unread. Before WP-252 that made the block `Mixed` and it was renamed whole,
    // moving the stayed `s` (N-D2). WP-252 D-skip: dispositions come from parsed
    // members, so the block is all stayers and kept.
    let a = "namespace legacy {\ninline int s() { return 0; }\n#ifdef NEVER\ninline int hidden() { return 1; }\n#endif\n}\n";
    let lp = pin_loop(
        "sf-e2-linkage-control",
        &rule(),
        "stay legacy::s()\n",
        &[("a.cpp", a)],
        Some(&o[0]),
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1));
    assert_eq!(post(&lp, "a.cpp"), a);
    // N-E1 (`e1-decl-elsewhere`): OPEN-1's pin stays `f`, whose declaration in `h.h`
    // sits in a `Mixed` block that is renamed whole (N-D2).
    let h = "#pragma once\nnamespace legacy {\nint f();\ninline int g2() { return 2; }\n}\n";
    let a = "#ifdef X\n#include \"dep/l.h\"\n#else\n#include \"h.h\"\n#endif\nnamespace legacy {\n#ifndef X\nint f() { return 1; }\n#endif\n}\n";
    let files = [("dep/l.h", OPEN2_DEP), ("h.h", h), ("a.cpp", a)];
    for (i, oo) in o.iter().enumerate() {
        let lp = pin_loop(&format!("n-e1-decl-elsewhere-{i}"), &rule(), "", &files, Some(oo));
        // (WP-193 package K3: `include_split` at the root, was `contested` at 6:11.)
        // WP-323 refuses the uncertified rooted spelling before the pin stays f.
        let r1 = BTreeSet::from([
            "refuse(include_split) a.cpp:6:1 pin legacy::f()".to_owned(),
            "refuse(declarator_placement_unknown) a.cpp:8:5 pin legacy::f()".to_owned(),
        ]);
        assert_eq!(&lp.refusals[0], &r1, "{i}");
        assert_eq!(post(&lp, "a.cpp"), a, "{i}");
        // Before WP-252 the stayed `f` was declared in `acme` and defined in `legacy`
        // (`h.h`'s `Mixed` block renamed whole). WP-252 H-F: that block refuses
        // `stay_not_honoured` pinning `g2`, and `h.h` is kept.
        let r2 = BTreeSet::from(["refuse(stay_not_honoured) h.h:2:1 pin legacy::g2()".to_owned()]);
        assert_eq!((&lp.end, lp.rounds, &lp.refusals[1]), (&End::Converged, 3, &r2), "{i}");
        assert_eq!(post(&lp, "h.h"), h, "{i}");
    }
}

// ---------------------------------------------------------------------------
// WP-193 fix round 6: the destination against every way a name reaches a scope.

/// The pre-image compiles under every observer and the rename with no refusal
/// does not, under some observer, for any reason (an ill-formed call once the new
/// namespace turns argument-dependent lookup off, a redefinition, an ambiguity).
fn rename_is_rejected(name: &str, files: &[(&str, &str)], obs: Obs<'_>, to: &str) {
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with(&format!("{name}-pre"), &pre, obs, &[]);
    compiled.unwrap();
    let naive = naive_rename(files, "namespace legacy {", to);
    let (_err_scratch, _err_tree, err) = compile_with(&format!("{name}-naive"), &naive, obs, &[]);
    let err = err.unwrap_err();
    let first = err.lines().find(|l| l.contains("error:")).unwrap_or("");
    eprintln!(
        "{name}: the rename with no refusal: {}",
        first.rsplit(": error: ").next().unwrap_or("")
    );
}

/// The rename with no refusal compiles (the refusal is conservative).
fn rename_compiles(name: &str, files: &[(&str, &str)], obs: Obs<'_>, to: &str) {
    let (_compile_scratch, _compile_tree, compiled) = compile_with(
        &format!("{name}-naive"),
        &naive_rename(files, "namespace legacy {", to),
        obs,
        &[],
    );
    compiled.unwrap();
}

/// The opening `to` writes under `r`.
fn opening_of(r: &MigrateRule) -> &'static str {
    match MigrateRule::format_path(&r.to).as_str() {
        "acme::v2" => "namespace acme::v2 {",
        _ => "namespace acme {",
    }
}

/// Round 1 refuses `to_ambiguous` at `site` pinning `pin`, round 2 keeps the
/// pre-image, and the rename with no refusal is rejected by clang.
fn assert_wf(
    name: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    site: &str,
    pin: &str,
) {
    rename_is_rejected(name, files, obs, opening_of(r));
    let lp = pin_loop(name, r, "", files, obs);
    let refused = format!("refuse(to_ambiguous) {site} pin {pin}");
    assert_refused_then_kept(name, &lp, &[refused.as_str()], files, obs);
}

/// The rule is refused `to_not_namespace` naming `what`, and the rename with no
/// refusal is rejected by clang.
fn assert_wf_not_namespace(name: &str, r: &MigrateRule, files: &[(&str, &str)], what: &str) {
    let to = if r.from.len() > 1 { "namespace acme {" } else { opening_of(r) };
    rename_is_rejected(name, files, None, to);
    assert_to_not_namespace(name, r, files, what);
}

/// WP-193 package K1's re-blessing of a control that renamed until fix round 9:
/// a declaration named `acme` that no lookup reaches from the new namespace's
/// uses. The rename with no refusal compiles (so the refusal is an
/// over-refusal), and predicate (b) refuses `to_ambiguous` at every renamed
/// opening; the pinned run keeps.
fn assert_wf_over_refused(name: &str, r: &MigrateRule, files: &[(&str, &str)]) {
    rename_compiles(name, files, None, opening_of(r));
    let lp = pin_loop(name, r, "", files, None);
    assert_ambiguous_kept(name, &lp, files, None);
}

/// The run renames every opening and the image compiles.
fn assert_wf_renamed(name: &str, r: &MigrateRule, files: &[(&str, &str)], file: &str) {
    let lp = pin_loop(name, r, "", files, None);
    assert_converged(name, &lp, None);
    assert!(post(&lp, file).contains("namespace acme"), "{name}: {}", post(&lp, file));
}

const OTHER_S_ACME: &str = "namespace other { struct S {}; constexpr int acme(S) { return 1; } }\n";

#[test]
fn wf1_a_function_argument_dependent_lookup_finds_refuses() {
    let g = "legacy::g()";
    let a1 = format!("{LG}#include \"dep/o.h\"\n");
    // `f1g-adl-fn`: a dependency's namespace-scope function found only by
    // argument-dependent lookup; the new `acme` turns it off ([basic.lookup.argdep]/3).
    let dep = format!(
        "#pragma once\n{OTHER_S_ACME}constexpr int u() {{ return acme(other::S{{}}); }}\nstatic_assert(u() == 1);\n"
    );
    assert_wf("f1g-adl-fn", &rule(), &[("dep/o.h", &dep), ("a.cpp", &a1)], None, "a.cpp:1:1", g);
    // `f1g-adl-hidden-friend`: a hidden friend of `other::S`.
    let dep = "#pragma once\nnamespace other { struct S { friend constexpr int acme(S) { return 1; } }; }\nconstexpr int u() { return acme(other::S{}); }\nstatic_assert(u() == 1);\n";
    let files = [("dep/o.h", dep), ("a.cpp", a1.as_str())];
    assert_wf("f1g-adl-hidden-friend", &rule(), &files, None, "a.cpp:1:1", g);
    // `f1g-adl-template`: a dependent call in a global function template.
    let dep = format!(
        "#pragma once\n{OTHER_S_ACME}template <class T> constexpr int h(T t) {{ return acme(t); }}\nstatic_assert(h(other::S{{}}) == 1);\n"
    );
    let files = [("dep/o.h", dep.as_str()), ("a.cpp", a1.as_str())];
    assert_wf("f1g-adl-template", &rule(), &files, None, "a.cpp:1:1", g);
    // `f1g-adl-owned-use`: the call in owned code after the block.
    let dep = format!("#pragma once\n{OTHER_S_ACME}");
    let a3 = format!(
        "#include \"dep/o.h\"\n{LG}constexpr int v() {{ return acme(other::S{{}}); }}\nstatic_assert(v() == 1);\n"
    );
    let files = [("dep/o.h", dep.as_str()), ("a.cpp", a3.as_str())];
    assert_wf("f1g-adl-owned-use", &rule(), &files, None, "a.cpp:2:1", g);
    // `f1g-adl-multi`: `--to acme::v2`, `v2(other::S{})` called inside an existing
    // `acme` (WP-193 package K1: such a `--to` is refused at the rule).
    let dep = "#pragma once\nnamespace other { struct S {}; constexpr int v2(S) { return 1; } }\nnamespace acme { constexpr int u() { return v2(other::S{}); } }\n";
    let use_ = "#pragma once\nnamespace acme { constexpr int w() { return v2(other::S{}); } }\nstatic_assert(acme::w() == 1);\n";
    let am = format!("#include \"dep/o.h\"\n{LG}#include \"dep/use.h\"\n");
    let files = [("dep/o.h", dep), ("dep/use.h", use_), ("a.cpp", am.as_str())];
    rename_is_rejected("f1g-adl-multi", &files, None, opening_of(&multi()));
    let lp = pin_loop("f1g-adl-multi", &multi(), "", &files, None);
    assert_to_tail("f1g-adl-multi", &lp);
    // Control (`f1g-adl-hidden-friend-global`): a global class's hidden friend is a
    // member of the destination's parent, refused at the rule as before.
    let dep = "#pragma once\nstruct S { friend constexpr int acme(S) { return 1; } };\nconstexpr int u() { return acme(S{}); }\nstatic_assert(u() == 1);\n";
    assert_wf_not_namespace(
        "f1g-adl-hidden-friend-global",
        &rule(),
        &[("dep/o.h", dep), ("a.cpp", &a1)],
        "`acme` is a friend function",
    );
}

#[test]
#[allow(clippy::too_many_lines, reason = "one table of argument-dependent lookup variants")]
fn wf1_variants_templates_friends_parents_and_observers() {
    let g = "legacy::g()";
    let a1 = format!("{LG}#include \"dep/o.h\"\n");
    let other_s = "namespace other { struct S {}; }\n";
    let cases: Vec<(&str, String)> = vec![
        // C++20: a call with explicit template arguments is looked up by
        // argument-dependent lookup too ([temp.names]/3).
        (
            "explicit-template-args",
            format!("{other_s}namespace other {{ template <class T> constexpr int acme(S) {{ return 1; }} }}\nconstexpr int u() {{ return acme<int>(other::S{{}}); }}\nstatic_assert(u() == 1);\n"),
        ),
        // A friend function template, in a class and in a class template.
        (
            "friend-template",
            "namespace other { struct S { template <class T> friend constexpr int acme(S, T) { return 1; } }; }\nconstexpr int u() { return acme(other::S{}, 0); }\nstatic_assert(u() == 1);\n".to_owned(),
        ),
        (
            "friend-in-class-template",
            "namespace other { template <class T> struct S { friend constexpr int acme(S) { return 1; } }; }\nconstexpr int u() { return acme(other::S<int>{}); }\nstatic_assert(u() == 1);\n".to_owned(),
        ),
        // The call in a member of a class template, instantiated and not.
        (
            "class-template-member-inst",
            format!("{OTHER_S_ACME}template <class T> struct W {{ static constexpr int f() {{ return acme(other::S{{}}); }} }};\nstatic_assert(W<int>::f() == 1);\n"),
        ),
        (
            "class-template-member-uninst",
            format!("{OTHER_S_ACME}template <class T> struct W {{ static constexpr int f() {{ return acme(other::S{{}}); }} }};\n"),
        ),
        (
            "class-template-member-dependent-uninst",
            format!("{OTHER_S_ACME}template <class T> struct W {{ static constexpr int f(T t) {{ return acme(t); }} }};\n"),
        ),
        // A friend declared and never defined: found only by argument-dependent lookup.
        (
            "friend-declared-only",
            "namespace other { struct S { friend int acme(S); }; }\ninline int u() { return acme(other::S{}); }\n".to_owned(),
        ),
    ];
    for (t, body) in &cases {
        let dep = format!("#pragma once\n{body}");
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a1.as_str())];
        assert_wf(&format!("wf1-v-{t}"), &rule(), &files, None, "a.cpp:1:1", g);
    }
    // Conservative: a friend in a class template no one instantiates, and a
    // block-scope function declaration in another namespace. No call can find them
    // through the new name here, but the rule asks for no use site.
    for (t, body) in [
        (
            "friend-uninstantiated",
            "namespace other { template <class T> struct S { template <class U> friend constexpr int acme(S, U) { return 1; } }; }\n",
        ),
        (
            "block-scope",
            "namespace other { struct S {}; inline int h(S s) { int acme(S); return acme(s); } }\n",
        ),
    ] {
        let name = format!("wf1-v-{t}");
        let dep = format!("#pragma once\n{body}");
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a1.as_str())];
        rename_compiles(&name, &files, None, "namespace acme {");
        let lp = pin_loop(&name, &rule(), "", &files, None);
        let refused = format!("refuse(to_ambiguous) a.cpp:1:1 pin {g}");
        assert_refused_then_kept(&name, &lp, &[refused.as_str()], &files, None);
    }
    // Control: an operator call cannot name the namespace, so the rename stands.
    let dep = format!(
        "#pragma once\n{other_s}namespace other {{ constexpr int operator+(S, S) {{ return 1; }} }}\nconstexpr int u() {{ return other::S{{}} + other::S{{}}; }}\nstatic_assert(u() == 1);\n"
    );
    assert_wf_renamed(
        "wf1-v-operator-control",
        &rule(),
        &[("dep/o.h", &dep), ("a.cpp", &a1)],
        "a.cpp",
    );
    // Controls: member functions, static or not, and member function templates of a
    // class or a class template are found by no argument-dependent lookup (LLVM's
    // `simple_ilist::sort` under `llvm => sort`), so the rename stood until fix
    // round 9; from WP-193 package K1 they refuse (predicate (b)), an over-refusal.
    let dep = "#pragma once\nstruct C1 { void acme(); };\nstruct C2 { static int acme(int); };\nstruct C3 { template <class T> void acme(T); };\ntemplate <class T> struct C4 { template <class U> void acme(U); void acme(); };\n";
    assert_wf_over_refused("wf1-v-member-control", &rule(), &[("dep/o.h", dep), ("a.cpp", &a1)]);
    // Plain and inline parents: `outer::legacy` to `outer::acme`, the call inside
    // `outer` (the new `outer::acme` is what ordinary lookup finds there).
    let r = rr("outer::legacy", "outer::acme");
    for (t, inl, pin) in [("plain", "", "outer::legacy::g()"), ("inline", "inline ", "legacy::g()")]
    {
        let h = format!(
            "#pragma once\n{inl}namespace outer {{\nnamespace legacy {{\nconstexpr int g() {{ return 2; }}\n}}\n}}\n"
        );
        let dep = format!(
            "#pragma once\n{OTHER_S_ACME}{inl}namespace outer {{ constexpr int u() {{ return acme(other::S{{}}); }} static_assert(u() == 1); }}\n"
        );
        let files = [
            ("h.h", h.as_str()),
            ("dep/o.h", dep.as_str()),
            ("a.cpp", "#include \"h.h\"\n#include \"dep/o.h\"\n"),
        ];
        assert_wf(&format!("wf1-v-{t}-parent"), &r, &files, None, "h.h:3:1", pin);
    }
    // The inline parent: a global call finds `outer::acme` through it.
    let h = "#pragma once\ninline namespace outer {\nnamespace legacy {\nconstexpr int g() { return 2; }\n}\n}\n";
    let dep = format!(
        "#pragma once\n{OTHER_S_ACME}constexpr int u() {{ return acme(other::S{{}}); }}\nstatic_assert(u() == 1);\n"
    );
    let files = [
        ("h.h", h),
        ("dep/o.h", dep.as_str()),
        ("a.cpp", "#include \"h.h\"\n#include \"dep/o.h\"\n"),
    ];
    assert_wf("wf1-v-inline-parent-global-call", &r, &files, None, "h.h:3:1", "legacy::g()");
    // The function only in a header one observer includes, in both orders.
    let dep = format!(
        "#pragma once\n{OTHER_S_ACME}constexpr int u() {{ return acme(other::S{{}}); }}\nstatic_assert(u() == 1);\n"
    );
    let a = format!("{LG}#ifdef X\n#include \"dep/o.h\"\n#endif\n");
    let files = [("dep/o.h", dep.as_str()), ("a.cpp", a.as_str())];
    for (i, o) in both_orders(&["-DX"], &[]).iter().enumerate() {
        assert_wf(&format!("wf1-v-one-observer-{i}"), &rule(), &files, Some(o), "a.cpp:1:1", g);
    }
}

#[test]
fn wf1_the_function_s_refusal_is_a_consulted_block_decision_positive_or_negative() {
    // As the directive's (FR5): the map consults the block decision of every
    // opening, refused or not (WP-175's negative lookups).
    use slip_model::migrate::consult_block_key;
    let with = format!("{OTHER_S_ACME}{LG}");
    let without = format!(
        "namespace other {{ struct S {{}}; constexpr int acmex(S) {{ return 1; }} }}\n{LG}"
    );
    for (t, src, refused) in [("with", &with, true), ("without", &without, false)] {
        let mut seen = None;
        let (_plan_scratch, _plan_tree, plan) =
            plan_observer(&format!("wf1-consult-{t}"), &[("a.cpp", src)], "a.cpp", |part| {
                seen = Some((part.file.clone(), part.blocks[0].clone()));
            });
        let plan = plan.unwrap();
        let (file, block) = seen.expect("a.cpp has a basis part");
        assert_eq!(
            block.refusals.iter().any(|r| r.kind == BlockRefusalKind::ToAmbiguous),
            refused,
            "{t}: {block:?}"
        );
        assert!(
            plan.consulted.keys.contains(&consult_block_key(&file, block.open_offset)),
            "{t}: the block decision is consulted"
        );
    }
}

#[test]
fn wf2_names_a_using_enum_or_an_anonymous_union_brings_are_recorded() {
    let a1 = format!("{LG}#include \"dep/o.h\"\n");
    let a0 = format!("#include \"dep/o.h\"\n{LG}");
    // `f1f-using-enum-global`: the enumerator enters the global namespace, the
    // destination's parent.
    let dep = "#pragma once\nnamespace other { enum E { acme = 1 }; }\nusing enum other::E;\nconstexpr int u() { return acme; }\nstatic_assert(u() == 1);\n";
    // (WP-193 package K1: Kiln's table holds the `using enum`'s shadow, a
    // using-declaration; the message named the enumerator until fix round 9.)
    assert_wf_not_namespace(
        "f1f-using-enum-global",
        &rule(),
        &[("dep/o.h", dep), ("a.cpp", &a1)],
        "`acme` is a using-declaration",
    );
    // `f1f-using-enum-nominated`: in `user`, which a global directive nominates.
    let dep = "#pragma once\nnamespace other { enum E { acme = 1 }; }\nnamespace user { using enum other::E; }\nusing namespace user;\nconstexpr int u() { return acme; }\nstatic_assert(u() == 1);\n";
    let files = [("dep/o.h", dep), ("a.cpp", a1.as_str())];
    assert_wf("f1f-using-enum-nominated", &rule(), &files, None, "a.cpp:1:1", "legacy::g()");
    // `f1f-using-enum-multi-parent`: `--to acme::v2`, `v2` brought into `acme`.
    let dep = "#pragma once\nnamespace other { enum E { v2 = 1 }; }\nnamespace acme { using enum other::E; constexpr int u() { return v2; } }\nstatic_assert(acme::u() == 1);\n";
    let am = format!("#include \"dep/o.h\"\n{LG}");
    let files = [("dep/o.h", dep), ("a.cpp", am.as_str())];
    // (WP-193 package K1: such a `--to` is refused at the rule.)
    rename_is_rejected("f1f-using-enum-multi-parent", &files, None, opening_of(&multi()));
    let lp = pin_loop("f1f-using-enum-multi-parent", &multi(), "", &files, None);
    assert_to_tail("f1f-using-enum-multi-parent", &lp);
    // `fx-anon-union-global`: a namespace-scope anonymous union's member.
    let dep = "#pragma once\nstatic union { int acme; };\ninline int u() { return acme; }\n";
    assert_wf_not_namespace(
        "fx-anon-union-global",
        &rule(),
        &[("dep/o.h", dep), ("a.cpp", &a0)],
        "`acme` is a member of an anonymous union",
    );
    // `fx-anon-union-nominated`: in `other`, which a global directive nominates.
    let dep = "#pragma once\nnamespace other { static union { int acme; }; }\nusing namespace other;\ninline int u() { return acme; }\n";
    let files = [("dep/o.h", dep), ("a.cpp", a1.as_str())];
    assert_wf("fx-anon-union-nominated", &rule(), &files, None, "a.cpp:1:1", "legacy::g()");
}

#[test]
#[allow(clippy::too_many_lines, reason = "one table of injected-name variants")]
fn wf2_variants_nesting_scopes_enum_kinds_and_parents() {
    let g = "legacy::g()";
    let a1 = format!("{LG}#include \"dep/o.h\"\n");
    let union_what = "`acme` is a member of an anonymous union";
    let enum_what = "`acme` is a using-declaration";
    // An anonymous struct inside an anonymous union, and a union in an unnamed
    // namespace, at global scope (the parent) and nominated.
    for (t, decl) in [
        ("anon-struct-in-union", "static union { struct { int acme; }; int y; };\n"),
        ("unnamed-ns-union", "namespace { union { int acme; }; }\n"),
    ] {
        // The use after the block: the unnamed namespace's member is in another
        // scope, so only a use can collide with the new name.
        let dep = format!("#pragma once\n{decl}inline int u() {{ return acme; }}\n");
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a1.as_str())];
        if t == "unnamed-ns-union" {
            // WP-193 package K1: an unnamed namespace's members are not entries of
            // the parent's table in Kiln, so predicate (a) does not see it and
            // predicate (b) refuses (`to_ambiguous`; `to_not_namespace` until K1).
            assert_wf(&format!("wf2-v-{t}-global"), &rule(), &files, None, "a.cpp:1:1", g);
        } else {
            assert_wf_not_namespace(&format!("wf2-v-{t}-global"), &rule(), &files, union_what);
        }
        let dep = format!(
            "#pragma once\nnamespace other {{ {decl}}}\nusing namespace other;\ninline int u() {{ return acme; }}\n"
        );
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a1.as_str())];
        assert_wf(&format!("wf2-v-{t}-nominated"), &rule(), &files, None, "a.cpp:1:1", g);
    }
    // `using enum` of a scoped enumeration (its enumerators are members of nothing
    // else) at global scope.
    let dep = "#pragma once\nnamespace other { enum class E { acme = 1 }; }\nusing enum other::E;\nconstexpr int u() { return static_cast<int>(acme); }\nstatic_assert(u() == 1);\n";
    assert_wf_not_namespace(
        "wf2-v-scoped-enum-global",
        &rule(),
        &[("dep/o.h", dep), ("a.cpp", &a1)],
        enum_what,
    );
    // `using enum` in a namespace nominated through a chain.
    let dep = "#pragma once\nnamespace other { enum class E { acme = 1 }; }\nnamespace z { using enum other::E; }\nnamespace y { using namespace z; }\nusing namespace y;\nconstexpr int u() { return static_cast<int>(acme); }\nstatic_assert(u() == 1);\n";
    let files = [("dep/o.h", dep), ("a.cpp", a1.as_str())];
    assert_wf("wf2-v-using-enum-nominated-chain", &rule(), &files, None, "a.cpp:1:1", g);
    // Prefix scopes, plain and inline: `outer::legacy` to `outer::acme`, with the
    // name entering `outer` (the parent) or the global namespace.
    let r = rr("outer::legacy", "outer::acme");
    for (t, inl, pin) in [("plain", "", "outer::legacy::g()"), ("inline", "inline ", "legacy::g()")]
    {
        let h = format!(
            "#pragma once\n{inl}namespace outer {{\nnamespace legacy {{\nconstexpr int g() {{ return 2; }}\n}}\n}}\n"
        );
        let a = "#include \"dep/o.h\"\n#include \"h.h\"\n";
        for (w, decl, what) in [
            (
                "using-enum",
                format!(
                    "namespace other {{ enum E {{ acme = 1 }}; }}\n{inl}namespace outer {{ using enum other::E; }}\n"
                ),
                "`outer::acme` is a using-declaration",
            ),
            (
                "anon-union",
                format!("{inl}namespace outer {{ static union {{ int acme; }}; }}\n"),
                "`outer::acme` is a member of an anonymous union",
            ),
        ] {
            let dep = format!("#pragma once\n{decl}");
            let files = [("h.h", h.as_str()), ("dep/o.h", dep.as_str()), ("a.cpp", a)];
            assert_wf_not_namespace(&format!("wf2-v-{w}-in-{t}-parent"), &r, &files, what);
        }
        // In the global namespace: found with the new `outer::acme` through an inline
        // `outer`, hidden by it inside a plain one (FR4's rule on the new names).
        let dep = format!(
            "#pragma once\nnamespace other {{ enum E {{ acme = 1 }}; }}\nusing enum other::E;\n{inl}namespace outer {{ constexpr int u() {{ return acme; }} static_assert(u() == 1); }}\n"
        );
        let files = [
            ("h.h", h.as_str()),
            ("dep/o.h", dep.as_str()),
            ("a.cpp", "#include \"h.h\"\n#include \"dep/o.h\"\n"),
        ];
        assert_wf(&format!("wf2-v-using-enum-global-{t}-parent"), &r, &files, None, "h.h:3:1", pin);
        let dep = format!(
            "#pragma once\nstatic union {{ int acme; }};\n{inl}namespace outer {{ inline int u() {{ return acme; }} }}\n"
        );
        let files = [
            ("h.h", h.as_str()),
            ("dep/o.h", dep.as_str()),
            ("a.cpp", "#include \"h.h\"\n#include \"dep/o.h\"\n"),
        ];
        assert_wf(&format!("wf2-v-anon-union-global-{t}-parent"), &r, &files, None, "h.h:3:1", pin);
    }
    // Controls, renamed until fix round 9: `using enum` in a class and at block
    // scope, an anonymous union in a class and at block scope, and an unscoped
    // enumerator of a namespace nothing nominates. From WP-193 package K1 each
    // refuses (predicate (b): a declaration named `acme`), an over-refusal.
    for (t, decl) in [
        (
            "using-enum-in-class",
            "namespace other { enum E { acme = 1 }; }\nstruct C { using enum other::E; };\n",
        ),
        (
            "using-enum-block",
            "namespace other { enum E { acme = 1 }; }\ninline int f() { using enum other::E; return acme; }\n",
        ),
        ("anon-union-in-class", "struct C { union { int acme; }; };\n"),
        ("anon-union-block", "inline int f() { union { int acme; }; acme = 1; return acme; }\n"),
        ("enumerator-elsewhere", "namespace other { enum E { acme = 1 }; }\n"),
    ] {
        let dep = format!("#pragma once\n{decl}");
        assert_wf_over_refused(
            &format!("wf2-ok-{t}"),
            &rule(),
            &[("dep/o.h", &dep), ("a.cpp", &a1)],
        );
    }
}

#[test]
fn fr6_the_other_ways_a_name_reaches_a_namespace_scope() {
    // The ways the earlier rounds' rules already cover, each with its shape here
    // where no other test has it (the list is in `docs/wp/WP-193.md` "Fix round 6").
    let g = "legacy::g()";
    let a1 = format!("{LG}#include \"dep/o.h\"\n");
    let a0 = format!("#include \"dep/o.h\"\n{LG}");
    // A friend class first declared by the friend declaration ([namespace.memdef]/3)
    // and an elaborated type specifier in a parameter ([basic.scope.pdecl]/7): each
    // declares a class in the innermost enclosing namespace.
    for (t, decl, what) in [
        ("friend-class", "struct X { friend struct acme; };\n", "`acme` is a friend class"),
        ("elaborated-param", "void f(struct acme *);\n", "`acme` is a class"),
    ] {
        let dep = format!("#pragma once\n{decl}");
        let name = format!("fr6-{t}-global");
        assert_to_not_namespace(&name, &rule(), &[("dep/o.h", &dep), ("a.cpp", &a0)], what);
        let dep = format!(
            "#pragma once\nnamespace other {{ {decl}struct acme {{ static constexpr int g() {{ return 1; }} }}; }}\nusing namespace other;\nstatic_assert(acme::g() == 1);\n"
        );
        let files = [("dep/o.h", dep.as_str()), ("a.cpp", a1.as_str())];
        assert_wf(&format!("fr6-{t}-nominated"), &rule(), &files, None, "a.cpp:1:1", g);
    }
    // A structured binding at namespace scope.
    let p = "struct P { int a, b; };\n";
    let dep = format!("#pragma once\n{p}auto [acme, b2] = P{{1, 2}};\n");
    let name = "fr6-binding-global";
    let files = [("dep/o.h", dep.as_str()), ("a.cpp", a0.as_str())];
    assert_to_not_namespace(name, &rule(), &files, "`acme` is a structured binding");
    let dep = format!(
        "#pragma once\nnamespace other {{ {p}auto [acme, b2] = P{{1, 2}}; }}\nusing namespace other;\ninline int u() {{ return acme; }}\n"
    );
    let files = [("dep/o.h", dep.as_str()), ("a.cpp", a1.as_str())];
    assert_wf("fr6-binding-nominated", &rule(), &files, None, "a.cpp:1:1", g);
    // A deduction guide names its class template, which is what is recorded.
    let dep = "#pragma once\nnamespace other { template <class T> struct acme { constexpr acme(T) {} static constexpr int g() { return 1; } }; acme(int) -> acme<int>; }\nusing namespace other;\nstatic_assert(acme<int>::g() == 1);\n";
    let files = [("dep/o.h", dep), ("a.cpp", a1.as_str())];
    assert_wf("fr6-deduction-guide-nominated", &rule(), &files, None, "a.cpp:1:1", g);
    // Using-declarations (re-check f's `f1f-using-decl-*`): in a nominated namespace
    // the name reaches the global scope; in a user namespace or a block it does not
    // (renamed until fix round 9; WP-193 package K1's predicate (b) refuses the
    // class `other::acme` itself, an over-refusal).
    let dep = "#pragma once\nnamespace other { struct acme { static constexpr int g() { return 1; } }; }\nnamespace user { using other::acme; }\nusing namespace user;\nconstexpr int u() { return acme::g(); }\nstatic_assert(u() == 1);\n";
    let files = [("dep/o.h", dep), ("a.cpp", a1.as_str())];
    assert_wf("f1f-using-decl-in-nominated", &rule(), &files, None, "a.cpp:1:1", g);
    for (t, dep) in [
        (
            "user-ns-ok",
            "#pragma once\nnamespace other { struct acme { static constexpr int g() { return 1; } }; }\nnamespace user { using other::acme; constexpr int u() { return acme::g(); } }\nstatic_assert(user::u() == 1);\n",
        ),
        (
            "block-ok",
            "#pragma once\nnamespace other { struct acme { static constexpr int g() { return 1; } }; }\nconstexpr int u() { using other::acme; return acme::g(); }\nstatic_assert(u() == 1);\n",
        ),
    ] {
        assert_wf_over_refused(
            &format!("f1f-using-decl-{t}"),
            &rule(),
            &[("dep/o.h", dep), ("a.cpp", &a1)],
        );
    }
}

#[test]
fn n_f4_a_directive_nominating_an_inline_child_does_not_reach_a_sibling() {
    // `using namespace other::v1;` reaches `other::v1` (and what it holds through
    // inline namespaces), not `other::acme` beside it: the directive's nominated
    // namespace is its canonical path, not the path qualified lookup sees it under.
    let dep = "#pragma once\nnamespace other { inline namespace v1 { struct x {}; } struct acme { static constexpr int g() { return 1; } }; }\nusing namespace other::v1;\n";
    let a = format!("#include \"dep/o.h\"\n{LG}");
    // (Renamed until fix round 9; WP-193 package K1's predicate (b) refuses the
    // class `other::acme` itself, an over-refusal.)
    assert_wf_over_refused(
        "n-f4-inline-child-sibling",
        &rule(),
        &[("dep/o.h", dep), ("a.cpp", &a)],
    );
    // Control: the same directive reaches a name inside the inline child.
    let dep = "#pragma once\nnamespace other { inline namespace v1 { struct acme { static constexpr int g() { return 1; } }; } }\nusing namespace other::v1;\nconstexpr int u() { return ::acme::g(); }\nstatic_assert(u() == 1);\n";
    let a = format!("{LG}#include \"dep/o.h\"\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    assert_wf("n-f4-inline-child-itself", &rule(), &files, None, "a.cpp:1:1", "legacy::g()");
}

#[test]
fn n_f2_a_late_destination_after_a_kept_first_opening_still_refuses() {
    // Re-check f's `f2-first-kept-*`: an over-refusal, kept (fails closed). The first
    // opening of `outer::legacy` is kept (`stay legacy::s()`, all stayers), the
    // destination is declared after it, and the later opening would extend it; the
    // order rule still judges at the first opening (`first_from` counts kept ones).
    // The pin `legacy::g()` cures it. WP-194 may narrow the rule.
    let r = rr("outer::legacy", "outer::acme");
    let s = "#pragma once\nstruct acme { static constexpr int g() { return 1; } };\n";
    let h2 = "#pragma once\ninline namespace outer {\nnamespace legacy {\nconstexpr int s() { return 0; }\n}\n}\n";
    let oa = "#pragma once\ninline namespace outer { namespace acme { constexpr int k() { return 3; } } }\n";
    let h3 = "#pragma once\ninline namespace outer {\nnamespace legacy {\nconstexpr int g() { return 2; }\n}\n}\n";
    let use_ = "#pragma once\nconstexpr int u() { return acme::g(); }\nstatic_assert(u() == 1);\n";
    for (t, a) in [
        (
            "decl-between",
            "#include \"dep/s.h\"\n#include \"h2.h\"\n#include \"dep/oa.h\"\n#include \"h3.h\"\n",
        ),
        (
            "use-between",
            "#include \"dep/s.h\"\n#include \"h2.h\"\n#include \"dep/use.h\"\n#include \"dep/oa.h\"\n#include \"h3.h\"\n",
        ),
    ] {
        let name = format!("f2-first-kept-{t}");
        let files = [
            ("dep/s.h", s),
            ("h2.h", h2),
            ("dep/oa.h", oa),
            ("dep/use.h", use_),
            ("h3.h", h3),
            ("a.cpp", a),
        ];
        // Renaming only `h3.h` compiles: the refusal is an over-refusal.
        let only_h3: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|(p, t)| {
                let t = if *p == "h3.h" {
                    t.replace("namespace legacy {", "namespace acme {")
                } else {
                    (*t).to_owned()
                };
                ((*p).to_owned(), t.into_bytes())
            })
            .collect();
        let (_compile_scratch, _compile_tree, compiled) =
            compile_with(&format!("{name}-h3"), &only_h3, None, &[]);
        compiled.unwrap();
        let lp = pin_loop(&name, &r, "stay legacy::s()\n", &files, None);
        assert_eq!(
            lp.refusals[0],
            BTreeSet::from(["refuse(to_ambiguous) h3.h:3:1 pin legacy::g()".to_owned()]),
            "{name}"
        );
        assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "{name}");
        assert_eq!(lp.policy, "stay legacy::s()\nstay legacy::g()\n", "{name}");
    }
}

#[test]
fn n_f3_directives_nominating_the_old_root_that_refuse_today() {
    // Re-check f's `f1h-*` that refuse correctly (the others are WP-195's).
    let g = "legacy::g()";
    // A dependency nominates `legacy`, which declares `acme`: the directive brings it.
    let dep = "#pragma once\nnamespace legacy { struct acme { static constexpr int g() { return 1; } }; }\nusing namespace legacy;\n";
    let use_ = "#pragma once\nconstexpr int u() { return acme::g(); }\nstatic_assert(u() == 1);\n";
    let a = format!("#include \"dep/l.h\"\n{LG}#include \"dep/use.h\"\n");
    let files = [("dep/l.h", dep), ("dep/use.h", use_), ("a.cpp", a.as_str())];
    let lp = pin_loop("f1h-nominates-old-root-dep-member", &rule(), "", &files, None);
    let refused = format!("refuse(to_ambiguous) a.cpp:2:1 pin {g}");
    assert_refused_then_kept(
        "f1h-nominates-old-root-dep-member",
        &lp,
        &[refused.as_str()],
        &files,
        None,
    );
    // A directive inside the renamed block nominating a namespace that holds `acme`.
    let dep = "#pragma once\nnamespace other { struct acme { static constexpr int g() { return 1; } }; }\n";
    let a = "#include \"dep/o.h\"\nnamespace legacy {\nusing namespace other;\nconstexpr int g() { return 2; }\n}\n";
    let files = [("dep/o.h", dep), ("a.cpp", a)];
    let lp = pin_loop("f1h-directive-inside-block", &rule(), "", &files, None);
    let refused = format!("refuse(to_ambiguous) a.cpp:2:1 pin {g}");
    assert_refused_then_kept("f1h-directive-inside-block", &lp, &[refused.as_str()], &files, None);
}

#[test]
fn n_f1_a_display_qualified_only_inside_its_template_arguments_pins_its_namespace() {
    // Under an inline root a partial specialisation displays `Z<int
    // type-parameter-0-0::*>`: the `::` is inside its template arguments, so
    // `policy_name` qualifies it. Before, both partial specialisations below pinned
    // as `Z<int type-parameter-0-0::*>`, and staying that stayed both.
    let h1 = "#pragma once\ninline namespace legacy {\ntemplate <class T> struct Z {};\ntemplate <class T> struct Z<int T::*> {};\n}\n";
    let h2 = "#pragma once\ninline namespace legacy {\ninline namespace sub {\ntemplate <class T> struct Z {};\ntemplate <class T> struct Z<int T::*> {};\n}\n}\n";
    let files = [("h1.h", h1), ("h2.h", h2), ("a.cpp", "#include \"h1.h\"\n#include \"h2.h\"\n")];
    // (`nested_opening` under `--to acme::v2` until fix round 9; WP-193 package K1 to
    // WP-298: `inline_unknown`, the second opening being an extension of the inline
    // entity.) From WP-298 Kiln records both openings written `inline`: both rename
    // in one round.
    let lp = probe("n-f1-two-blocks", &rule(), "", &files, None);
    assert_converged("n-f1-two-blocks", &lp, None);
    assert_eq!((lp.rounds, &lp.refusals[0]), (1, &BTreeSet::new()));
    assert_eq!(post(&lp, "h1.h"), h1.replace("legacy", "acme"));
    assert_eq!(post(&lp, "h2.h"), h2.replace("legacy", "acme"));
    // The pins, each its own namespace's: `h2.h` reopens `legacy` without `inline`,
    // so both openings refuse `inline_mismatch` (the root is inline).
    let h2_plain = h2.replacen("inline namespace legacy", "namespace legacy", 1);
    let plain_files = [
        ("h1.h", h1),
        ("h2.h", h2_plain.as_str()),
        ("a.cpp", "#include \"h1.h\"\n#include \"h2.h\"\n"),
    ];
    let lp = pin_loop("n-f1-two-blocks-pins", &rule(), "", &plain_files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from([
            "refuse(inline_mismatch) h1.h:2:1 pin legacy::Z, legacy::Z<int type-parameter-0-0::*>"
                .to_owned(),
            "refuse(inline_mismatch) h2.h:2:1 pin legacy::sub::Z, legacy::sub::Z<int type-parameter-0-0::*>"
                .to_owned(),
        ])
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2));
    // The old spelling names nothing now.
    let lp =
        pin_loop("n-f1-old-spelling", &rule(), "stay Z<int type-parameter-0-0::*>\n", &files, None);
    assert!(matches!(&lp.end, End::FoldError(e) if e.contains("names no entity")), "{:?}", lp.end);
    // Two namespaces reached through inline namespaces (`legacy::sub::Z` and
    // `legacy::v1::sub::Z`) both render `sub::Z` (`224r` §1.3): `stay sub::Z` is a
    // name target (a set, with no ambiguity guard), so the fold converges with both
    // units staying and the binding note listing both unit ids.
    let a = "#include \"dep/acme.h\"\ninline namespace legacy {\nnamespace sub {\ntemplate <class T> struct Z {};\n}\ninline namespace v1 {\nnamespace sub {\ntemplate <class T> struct Z {};\n}\n}\n}\n";
    let files = [("dep/acme.h", "#pragma once\nnamespace acme {}\n"), ("a.cpp", a)];
    let lp = pin_loop("n-f1-mid-inline", &rule(), "", &files, None);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(inline_mismatch) a.cpp:2:1 pin sub::Z, sub::Z".to_owned()])
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2));
    let notes = &lp.last.as_ref().expect("converged round").fold_notes;
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("policy: stay sub::Z binds 2 units:") && n.contains("(@")),
        "expected multi-unit binding note with unit ids, got {notes:?}"
    );
    assert_eq!(
        lp.last.as_ref().unwrap().actual_post.get("a.cpp").unwrap().as_slice(),
        a.as_bytes()
    );
}

#[test]
fn audit_a1_an_inline_the_text_does_not_join_to_the_name_refuses() {
    // Audit A1 (WP-193 fix round 6): whether an opening is written `inline` is read
    // from its text. A comment or a line splice between `inline` and the name made
    // it read "not inline", which failed open: here the renamed opening is the only
    // `inline` one and a read-only reopening is plain (WD2), so renaming it would
    // leave `outer::legacy` first declared non-inline and `outer::b()` unfound. Now
    // such text refuses (`inline_mismatch`) as the clean spelling does. From WP-193
    // package K1 no text is read: the plain reopening is an extension of an inline
    // entity, so every opening of the root refused `inline_unknown`; from WP-298
    // Kiln records the reopening written without `inline` (`inline_mismatch`).
    let r = rr("outer::legacy", "outer::acme");
    let k = "#pragma once\nnamespace outer::legacy {\ninline int b() { return 2; }\n}\n";
    let use_ = "#pragma once\ninline int u() { return outer::b(); }\n";
    let a = "#include \"h.h\"\n#include \"dep/k.h\"\n#include \"dep/use.h\"\n";
    for (t, open) in [
        ("clean", "namespace outer::inline legacy {\n"),
        ("comment", "namespace outer::inline /* v1 */ legacy {\n"),
        ("line-comment", "namespace outer::inline // v1\nlegacy {\n"),
        ("splice", "namespace outer::inline \\\nlegacy {\n"),
        // A splice inside the keyword itself: the text holds no `inline` word.
        ("splice-in-keyword", "namespace outer::inl\\\nine legacy {\n"),
    ] {
        let name = format!("a1-{t}");
        let h = format!("#pragma once\n{open}inline int a() {{ return 1; }}\n}}\n");
        let files = [("h.h", h.as_str()), ("dep/k.h", k), ("dep/use.h", use_), ("a.cpp", a)];
        let lp = pin_loop(&name, &r, "", &files, None);
        assert_refused_then_kept(
            &name,
            &lp,
            &["refuse(inline_mismatch) h.h:2:1 pin outer::a()"],
            &files,
            None,
        );
    }
    // The keyword at the opening's start is read from its first token, whatever
    // follows it.
    let k = "#pragma once\nnamespace legacy {\ninline int b() { return 2; }\n}\n";
    let use_ = "#pragma once\ninline int u() { return b(); }\n";
    for (t, open) in [
        ("first-token", "inline namespace legacy {\n"),
        ("first-token-comment", "inline /* v1 */ namespace legacy {\n"),
    ] {
        let name = format!("a1-{t}");
        let h = format!("#pragma once\n{open}inline int a() {{ return 1; }}\n}}\n");
        let files = [("h.h", h.as_str()), ("dep/k.h", k), ("dep/use.h", use_), ("a.cpp", a)];
        let lp = pin_loop(&name, &rule(), "", &files, None);
        assert_refused_then_kept(
            &name,
            &lp,
            &["refuse(inline_mismatch) h.h:2:1 pin legacy::a()"],
            &files,
            None,
        );
    }
    // An `inline` word in a comment: the reader of fix rounds 6 to 9 refused the
    // only opening. From WP-193 package K1 the entity is non-inline, so the opening
    // is written plain (a theorem on Kiln's records) and renames.
    let h =
        "#pragma once\nnamespace outer:: /* inline */ legacy {\ninline int a() { return 1; }\n}\n";
    let files = [("h.h", h), ("a.cpp", "#include \"h.h\"\n")];
    let lp = probe("a1-inline-in-comment", &r, "", &files, None);
    assert_converged("a1-inline-in-comment", &lp, None);
    assert_eq!(post(&lp, "h.h"), h.replace(" legacy {", " acme {"));
    // A comment or a line splice in a plain opening is outside the whitelist too
    // (fix round 7): see `fr7_over_refusals_until_kiln_records_the_written_inline`.
}

// ---------------------------------------------------------------------------
// WP-193 fix round 7: the written-`inline` reader is a whitelist that fails
// closed by construction (`opening_inline`; re-check g's GA1 and G-C1): an
// opening answered `Inline` or `Plain` only when the text from its first token to
// its name was one of [namespace.def]'s forms in letters, digits, `_`, `:` and
// blanks; anything else refused `inline_mismatch` with the block's movers as pins.
// From WP-298 Kiln records the written `inline` per opening (`Ast::written_inline`,
// ex-ledger row 37) and the tests below assert Kiln's reading.

/// Round 1 refuses `inline_mismatch` at `site` pinning `pin`, round 2 keeps the
/// pre-image, and clang accepts it under every observer: an opening of an inline
/// root that Kiln records written without `inline` (WP-298, `Ast::written_inline`;
/// `inline_unknown` from WP-193 package K1 to WP-298, `inline_mismatch` from the
/// reader of fix rounds 4 to 9).
fn assert_plain_reopening_refused(
    name: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    site: &str,
    pin: &str,
) {
    let lp = pin_loop(name, r, "", files, obs);
    let refused = format!("refuse(inline_mismatch) {site} pin {pin}");
    assert_refused_then_kept(name, &lp, &[refused.as_str()], files, obs);
}

/// [`assert_plain_reopening_refused`] where the use of the moved name, at `r4`, reaches it
/// through the inline root unwritten: R4 `inline_view` beside it, pinning `pin`,
/// then `pin none` until KR-5 (WP-249 FR1, [`assert_refused_then_r4`]).
fn assert_plain_reopening_refused_r4(
    name: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    (site, pin): (&str, &str),
    r4: &str,
) {
    let lp = pin_loop(name, r, "", files, obs);
    let refused = format!("refuse(inline_mismatch) {site} pin {pin}");
    assert_refused_then_r4(name, &lp, &[refused.as_str()], &[(r4, Some(pin))], files, obs);
}

/// Round 1 refuses `inline_mismatch` at `site` pinning `pin`, round 2 keeps the
/// pre-image, and clang accepts it under every observer.
fn assert_a1_refused(
    name: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    site: &str,
    pin: &str,
) {
    let lp = pin_loop(name, r, "", files, obs);
    let refused = format!("refuse(inline_mismatch) {site} pin {pin}");
    assert_refused_then_kept(name, &lp, &[refused.as_str()], files, obs);
}

/// The destination `inline namespace acme`, with a global `g(long)` that an
/// unqualified `g(0)` after the block finds only while `legacy` is not inline.
const DEP_INLINE_ACME_G: &str =
    "#pragma once\ninline namespace acme {}\nconstexpr int g(long) { return 1; }\n";
const DEP_ACME: &str = "#pragma once\nnamespace acme {}\n";
const DEP_A_ACME: &str = "#pragma once\nnamespace a { namespace acme {} }\n";
const G2: &str = "constexpr int g() { return 2; }";

#[test]
fn ga1_openings_the_whitelist_does_not_read_refuse() {
    // Re-check g's eight shapes. In each, the round-6 reader answered `Inline` or
    // `Plain` wrongly and the renamed image is one clang rejects or that changes
    // meaning (`.build/review-193/g/cxx/a1_*`).
    let g_int = "legacy::g(int)";
    // `g4-line-comment-inline-dest-inline`: a line comment ends in `inline`.
    // `g4-block-then-line-comment-inline`: a block comment, then such a line comment.
    // `g5-define-line-inline`: a directive line ends in `inline`.
    for (t, open) in [
        ("g4-line-comment-inline-dest-inline", "namespace // was inline\nlegacy"),
        ("g4-block-then-line-comment-inline", "namespace /* x */ // inline\n  legacy"),
        ("g5-define-line-inline", "namespace\n#define Q inline\nlegacy"),
    ] {
        let a = format!(
            "#include \"dep/o.h\"\n{open} {{ constexpr int g(int) {{ return 2; }} }}\nstatic_assert(g(0) == 1);\n"
        );
        let files = [("dep/o.h", DEP_INLINE_ACME_G), ("a.cpp", a.as_str())];
        assert_a1_refused(t, &rule(), &files, None, "a.cpp:2:1", g_int);
    }
    // `g5-extern-cxx-inline`: an `extern "C++"` prefix.
    let a = format!("#include \"dep/o.h\"\nextern \"C++\" inline namespace legacy {{ {G2} }}\n");
    let files = [("dep/o.h", DEP_ACME), ("a.cpp", a.as_str())];
    assert_a1_refused("g5-extern-cxx-inline", &rule(), &files, None, "a.cpp:2:1", "legacy::g()");
    // `g6-export-inline`: an `export` prefix in a module interface unit.
    let a = format!(
        "module;\n#include \"dep/o.h\"\nexport module m;\nexport inline namespace legacy {{ {G2} }}\n"
    );
    let files = [("dep/o.h", DEP_ACME), ("a.cpp", a.as_str())];
    let o: &[(&str, &[&str])] = &[("a.cpp", &["-xc++-module"])];
    assert_a1_refused("g6-export-inline", &rule(), &files, Some(o), "a.cpp:4:1", "legacy::g()");
    // `g4-macro-inline-nested`, `g4-macro-inline-name-nested`: `inline` from a
    // macro in a nested-form opening.
    let ra = rr("a::legacy", "a::acme");
    // `legacy` is inline, so its member displays as `a::g()`.
    for (t, mac) in [
        ("g4-macro-inline-nested", "#define INL inline\nnamespace a::INL legacy"),
        ("g4-macro-inline-name-nested", "#define IL inline legacy\nnamespace a::IL"),
    ] {
        let a = format!("#include \"dep/o.h\"\n{mac} {{ {G2} }}\n");
        let files = [("dep/o.h", DEP_A_ACME), ("a.cpp", a.as_str())];
        if t == "g4-macro-inline-name-nested" {
            // WP-193 package K3: the name is a macro body token, so the fold refuses
            // `macro_body` (`kiln/token-uses`) beside `inline_mismatch`.
            let lp = pin_loop(t, &ra, "", &files, None);
            let refused = [
                "refuse(inline_mismatch) a.cpp:3:1 pin a::g()",
                "refuse(macro_body) a.cpp:3:1 pin a::g()",
            ];
            assert_refused_then_kept(t, &lp, &refused, &files, None);
        } else {
            assert_a1_refused(t, &ra, &files, None, "a.cpp:3:1", "a::g()");
        }
    }
    // `g4-trigraph-splice`: `??/` splices the keyword under `-trigraphs`.
    // `g-c1-crlf-splice`: a backslash, `\r\n` splice in the keyword (G-C1; it kills
    // re-check g's mutant G1 on the round-6 reader).
    let o: &[(&str, &[&str])] = &[("a.cpp", &["-trigraphs"])];
    for (t, open, obs) in [
        ("g4-trigraph-splice", "inl??/\nine namespace legacy", Some(o)),
        ("g-c1-crlf-splice", "inl\\\r\nine namespace legacy", None),
        ("g-c1-lf-splice", "inl\\\nine namespace legacy", None),
    ] {
        let a = format!("#include \"dep/o.h\"\n{open} {{ {G2} }}\n");
        let files = [("dep/o.h", DEP_ACME), ("a.cpp", a.as_str())];
        assert_a1_refused(t, &rule(), &files, obs, "a.cpp:2:1", "legacy::g()");
    }
    // An attribute before the name, with an inline destination.
    let a = "#include \"dep/o.h\"\nnamespace [[deprecated]] legacy { constexpr int g(int) { return 2; } }\nstatic_assert(g(0) == 1);\n";
    let files = [("dep/o.h", DEP_INLINE_ACME_G), ("a.cpp", a)];
    assert_a1_refused("ga1-attribute-dest-inline", &rule(), &files, None, "a.cpp:2:1", g_int);
}

#[test]
fn fr7_over_refusals_until_kiln_records_the_written_inline() {
    // Openings the whitelist of fix rounds 7 to 9 refused although the rename is
    // sound (`docs/wp/WP-193.md` "Fix round 7"). From WP-193 package K1 they are
    // not over-refusals any more: a non-inline entity's openings are written plain
    // (Kiln rejects `inline` on its extensions) and an inline entity's first
    // declaration is written inline, so each renames by its name token alone, in
    // one round, and the image compiles.
    let g = "legacy::g()";
    for (t, open, obs) in [
        // An attribute (`namespace [[attr]] X`).
        ("fr7-over-attribute", "namespace [[deprecated]] legacy", None),
        // `extern "C++"` around an opening.
        ("fr7-over-extern-cxx", "extern \"C++\" namespace legacy", None),
        // A comment or a line splice in a plain opening (round 6's controls).
        ("fr7-over-comment", "namespace /**/ legacy", None),
        // (A splice right before the name is in the name's token, not in the run:
        // `namespace \\\nlegacy` reads `Plain` and its rename refuses `not_plain`.)
        ("fr7-over-splice", "namespace\\\n legacy", None),
        // A macro that expands to nothing.
        ("fr7-over-empty-macro", "#define E\nnamespace E legacy", None),
    ] {
        let a = format!("{open} {{ {G2} }}\n");
        let files = [("a.cpp", a.as_str())];
        let lp = probe(t, &rule(), "", &files, obs);
        assert_converged(t, &lp, obs);
        assert_eq!(post(&lp, "a.cpp"), a.replace(" legacy {", " acme {"), "{t}: {g}");
    }
    // `export inline namespace` and `export namespace` in a module interface unit.
    let o: &[(&str, &[&str])] = &[("a.cpp", &["-xc++-module"])];
    for (t, open) in [
        ("fr7-over-export-inline", "export inline namespace legacy"),
        ("fr7-over-export", "export namespace legacy"),
    ] {
        let a = format!("export module m;\n{open} {{ {G2} }}\n");
        let files = [("a.cpp", a.as_str())];
        let lp = probe(t, &rule(), "", &files, Some(o));
        assert_converged(t, &lp, Some(o));
        assert_eq!(post(&lp, "a.cpp"), a.replace(" legacy {", " acme {"), "{t}");
    }
    // A macro spelling an enclosing component: the form holds, the word is not the
    // component's written name.
    let a = format!("#define A outer\nnamespace A::legacy {{ {G2} }}\n");
    let files = [("a.cpp", a.as_str())];
    let r = rr("outer::legacy", "outer::acme");
    let lp = probe("fr7-over-component-macro", &r, "", &files, None);
    assert_converged("fr7-over-component-macro", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a.replace("::legacy {", "::acme {"));
}

#[test]
fn fr7_a_macro_named_like_a_keyword_cannot_pass_the_whitelist() {
    // `#define inline` (empty): `namespace a::inline legacy` is written plain. The
    // text is a whitelisted form read `Inline`; the record condition refuses it,
    // the opening being the entity's first declaration whose AST flag is plain.
    // Read `Inline`, the inline destination would match and the block be renamed
    // to `namespace a::acme`, reopening an inline namespace as non-inline.
    let ra = rr("a::legacy", "a::acme");
    let dep = "#pragma once\nnamespace a { inline namespace acme {} }\n";
    let a =
        format!("#include \"dep/o.h\"\n#define inline\nnamespace a::inline legacy {{ {G2} }}\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    assert_a1_refused("fr7-keyword-macro-first", &ra, &files, None, "a.cpp:3:1", "a::legacy::g()");
    // The same text in a non-first declaration of an inline root: the form check
    // refuses `namespace inline legacy` (an `inline` before the first component).
    let dep = "#pragma once\ninline namespace legacy {}\n";
    let a = format!("#include \"dep/o.h\"\n#define inline\nnamespace inline legacy {{ {G2} }}\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    // (`inline_unknown` from WP-193 package K1 to WP-298; Kiln records the
    // opening plain: the `inline` is the empty macro's.)
    assert_plain_reopening_refused(
        "fr7-keyword-macro-form",
        &rule(),
        &files,
        None,
        "a.cpp:3:1",
        "legacy::g()",
    );
}

#[test]
fn fr7_the_whitelisted_forms_read_and_rename() {
    // Controls: each form of [namespace.def], with every whitelisted blank, renames.
    for (t, r, open) in [
        ("fr7-form-plain", rule(), "namespace legacy"),
        ("fr7-form-inline", rule(), "inline namespace legacy"),
        ("fr7-form-nested", rr("outer::legacy", "outer::acme"), "namespace outer::legacy"),
        (
            "fr7-form-nested-inline",
            rr("outer::legacy", "outer::acme"),
            "namespace outer::inline legacy",
        ),
        (
            "fr7-form-nested-inline-inner",
            rr("outer::v1::legacy", "outer::v1::acme"),
            "namespace outer::inline v1::legacy",
        ),
        (
            "fr7-form-blanks",
            rr("outer::legacy", "outer::acme"),
            "namespace \t\r\n\x0b\x0c outer \t:: \r\n legacy",
        ),
        ("fr7-form-blanks-inline", rule(), "inline\r\n\t\x0b\x0cnamespace\r\nlegacy"),
    ] {
        let a = format!("{open} {{ {G2} }}\n");
        let files = [("a.cpp", a.as_str())];
        let lp = pin_loop(t, &r, "", &files, None);
        assert_converged(t, &lp, None);
        assert!(post(&lp, "a.cpp").contains("acme {"), "{t}: {}", post(&lp, "a.cpp"));
    }
}

// ---------------------------------------------------------------------------
// WP-193 fix round 8: re-check h's HA1, HC1 and HC2 (`docs/wp/WP-193.md` "Fix
// round 8"). The bug class: a byte reading of the opening trusted where nothing
// checks it against Kiln's record. `opening_inline` now answers `Unclear` when a
// word of the run names a macro defined anywhere in the unit (Kiln's
// `PpRecord::defs()`, command-line definitions included), and checks its reading
// against the entity's `NamespaceData::INLINE` on every declaration, not only the
// first.

/// The pre-image compiles under every observer, and the image Slip wrote before
/// fix round 8 (the opening's name `legacy` renamed in every file not under
/// `dep/`, here by replacing `open` with `renamed`) is rejected or changes
/// meaning: clang's first error contains `want`.
fn old_image_fails(
    name: &str,
    files: &[(&str, &str)],
    obs: Obs<'_>,
    open: &str,
    renamed: &str,
    want: &str,
) {
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with(&format!("{name}-pre"), &pre, obs, &[]);
    compiled.unwrap();
    let old = naive_rename(files, open, renamed);
    assert_ne!(old, pre, "{name}: `{open}` is not in the owned files");
    let (_err_scratch, _err_tree, err) = compile_with(&format!("{name}-old"), &old, obs, &[]);
    let err = err.unwrap_err();
    assert!(err.contains(want), "{name}: want `{want}`: {err}");
}

/// The dependency's first declaration of the inline `a::legacy`.
const DEP_A_INLINE_LEGACY: &str =
    "#pragma once\nnamespace a { inline namespace legacy { constexpr int f() { return 1; } } }\n";
/// `g(long)` in `a`, which an unqualified `g(0)` finds once `a::legacy`'s `g(int)`
/// is no longer in an inline namespace.
const USE_A_G_LONG: &str =
    "namespace a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n";
const NESTED_PLAIN_BY_MACRO: &str = "#define inline\nnamespace a::inline legacy";
const G_INT: &str = "{ constexpr int g(int) { return 2; } }";
const STATIC_ASSERT: &str = "static assertion failed";

#[test]
fn ha1_a_later_nested_opening_written_plain_by_a_keyword_macro_refuses() {
    // Re-check h's HA1: `#define inline` (empty) makes the later opening
    // `namespace a::inline legacy` plain, while its text is a whitelisted form read
    // `Inline` and the root is inline (its first declaration is the dependency's, or
    // is kept by `stay`), so neither SF-C1 nor WD2 nor the first-declaration record
    // check fired: round 1 renamed it to the first, plain, `a::acme`. Now the macro
    // check refuses it. From WP-193 package K1 to WP-298 the opening was an
    // extension of an inline entity, `inline_unknown` however written; from WP-298
    // Kiln records it plain (the `inline` is the empty macro's): `inline_mismatch`.
    let ra = rr("a::legacy", "a::acme");
    let renamed = "namespace a::inline acme";
    // `h1c`: a global-namespace-like overload `a::g(long)` is chosen after the
    // rename (a meaning change).
    let a = format!(
        "#include \"dep/o.h\"\n{NESTED_PLAIN_BY_MACRO} {G_INT}\n#undef inline\n{USE_A_G_LONG}"
    );
    let files = [("dep/o.h", DEP_A_INLINE_LEGACY), ("a.cpp", a.as_str())];
    old_image_fails("h1c", &files, None, "namespace a::inline legacy", renamed, STATIC_ASSERT);
    // WP-249 FR1: `g(0)` reaches `a::g(int)` through the inline root (R4).
    assert_plain_reopening_refused_r4(
        "h1c",
        &ra,
        &files,
        None,
        ("a.cpp:3:1", "a::g(int)"),
        "a.cpp:5:65",
    );
    // `h1h`: an unqualified call with no overload no longer finds `g`.
    let a = format!(
        "#include \"dep/o.h\"\n{NESTED_PLAIN_BY_MACRO} {G_INT}\n#undef inline\nnamespace a {{ static_assert(g(0) == 2); }}\n"
    );
    let files = [("dep/o.h", DEP_A_INLINE_LEGACY), ("a.cpp", a.as_str())];
    let undeclared = "use of undeclared identifier 'g'";
    old_image_fails("h1h", &files, None, "namespace a::inline legacy", renamed, undeclared);
    assert_plain_reopening_refused_r4(
        "h1h",
        &ra,
        &files,
        None,
        ("a.cpp:3:1", "a::g(int)"),
        "a.cpp:5:29",
    );
    // `h1f`: the destination, inline, in a dependency included after the block.
    let late = "#pragma once\nnamespace a { inline namespace acme {} }\n";
    let a = format!(
        "#include \"dep/o.h\"\n{NESTED_PLAIN_BY_MACRO} {{ {G2} }}\n#undef inline\n#include \"dep/late.h\"\n"
    );
    let files = [("dep/o.h", DEP_A_INLINE_LEGACY), ("dep/late.h", late), ("a.cpp", a.as_str())];
    let reopened = "non-inline namespace cannot be reopened as inline";
    old_image_fails("h1f", &files, None, "namespace a::inline legacy", renamed, reopened);
    assert_plain_reopening_refused("h1f", &ra, &files, None, "a.cpp:3:1", "a::g()");
    // `h1g`: the first declaration owned and kept by `stay a::f()`.
    let a = format!(
        "namespace a {{ inline namespace legacy {{ constexpr int f() {{ return 1; }} }} }}\n{NESTED_PLAIN_BY_MACRO} {G_INT}\n#undef inline\n{USE_A_G_LONG}"
    );
    let files = [("a.cpp", a.as_str())];
    let lp = pin_loop("h1g", &ra, "stay a::f()\n", &files, None);
    let refused = "refuse(inline_mismatch) a.cpp:3:1 pin a::g(int)";
    let r4 = [("a.cpp:5:65", Some("a::g(int)"))];
    assert_refused_then_r4("h1g", &lp, &[refused], &r4, &files, None);
}

#[test]
fn ha1_variants_where_the_macro_is_and_where_the_first_declaration_is() {
    // The implementer's variants of HA1 (fix round 8). Before the round each
    // converged in round 1 to an image clang rejects or whose `static_assert`
    // fails; each refused `inline_mismatch` from fix round 8 (`inline_unknown`
    // from WP-193 package K1 to WP-298), keeping the pre-image.
    let ra = rr("a::legacy", "a::acme");
    let open = "namespace a::inline legacy";
    let renamed = "namespace a::inline acme";
    let kw = "#pragma once\n#define inline\n";
    // The macro in an owned header and in a read-only dependency header.
    for (t, kw_path) in [("v-inl-owned-hdr", "kw.h"), ("v-inl-dep-hdr", "dep/kw.h")] {
        let a = format!(
            "#include \"dep/o.h\"\n#include \"{kw_path}\"\n{open} {G_INT}\n#undef inline\n{USE_A_G_LONG}"
        );
        let files = [("dep/o.h", DEP_A_INLINE_LEGACY), (kw_path, kw), ("a.cpp", a.as_str())];
        old_image_fails(t, &files, None, open, renamed, STATIC_ASSERT);
        // WP-249 FR1: `g(0)` reaches `a::g(int)` through the inline root (R4).
        assert_plain_reopening_refused_r4(
            t,
            &ra,
            &files,
            None,
            ("a.cpp:3:1", "a::g(int)"),
            "a.cpp:5:65",
        );
    }
    // The macro on the command line (`-Dinline=`); the dependency guards its own
    // `inline` with `push_macro`/`pop_macro`.
    let dep_pp = "#pragma once\n#pragma push_macro(\"inline\")\n#undef inline\nnamespace a { inline namespace legacy { constexpr int f() { return 1; } } }\n#pragma pop_macro(\"inline\")\n";
    let o: &[(&str, &[&str])] = &[("a.cpp", &["-Dinline="])];
    let a = format!("#include \"dep/o.h\"\n{open} {G_INT}\n#undef inline\n{USE_A_G_LONG}");
    let files = [("dep/o.h", dep_pp), ("a.cpp", a.as_str())];
    old_image_fails("v-inl-cmdline", &files, Some(o), open, renamed, STATIC_ASSERT);
    let unknown = ("a.cpp:2:1", "a::g(int)");
    assert_plain_reopening_refused_r4("v-inl-cmdline", &ra, &files, Some(o), unknown, "a.cpp:4:65");
    // The same with the first declaration owned and kept by `stay`.
    let a = format!(
        "#pragma push_macro(\"inline\")\n#undef inline\nnamespace a {{ inline namespace legacy {{ constexpr int f() {{ return 1; }} }} }}\n#pragma pop_macro(\"inline\")\n{open} {G_INT}\n#undef inline\n{USE_A_G_LONG}"
    );
    let files = [("a.cpp", a.as_str())];
    old_image_fails("v-first-stay-cmdline", &files, Some(o), open, renamed, STATIC_ASSERT);
    let lp = pin_loop("v-first-stay-cmdline", &ra, "stay a::f()\n", &files, Some(o));
    let refused = "refuse(inline_mismatch) a.cpp:5:1 pin a::g(int)";
    let r4 = [("a.cpp:7:65", Some("a::g(int)"))];
    assert_refused_then_r4("v-first-stay-cmdline", &lp, &[refused], &r4, &files, Some(o));
    // The macro at the innermost component of a three-part opening.
    let dep3 = "#pragma once\nnamespace a::b { inline namespace legacy { constexpr int f() { return 1; } } }\n";
    let a = format!(
        "#include \"dep/o.h\"\n#define inline\nnamespace a::b::inline legacy {G_INT}\n#undef inline\nnamespace a::b {{ constexpr int g(long) {{ return 1; }} static_assert(g(0) == 2); }}\n"
    );
    let files = [("dep/o.h", dep3), ("a.cpp", a.as_str())];
    let (o3, r3) = ("namespace a::b::inline legacy", "namespace a::b::inline acme");
    old_image_fails("v-pos-inner3", &files, None, o3, r3, STATIC_ASSERT);
    let rab = rr("a::b::legacy", "a::b::acme");
    let unknown = ("a.cpp:3:1", "a::b::g(int)");
    assert_plain_reopening_refused_r4("v-pos-inner3", &rab, &files, None, unknown, "a.cpp:5:68");
    // The macro before a middle component: the root `a::b` is the implicit opening
    // `namespace a::inline b` of `namespace a::inline b::legacy`.
    let dep_middle =
        "#pragma once\nnamespace a { inline namespace b { constexpr int f() { return 1; } } }\n";
    let a = "#include \"dep/o.h\"\n#define inline\nnamespace a::inline b::legacy { constexpr int g(int) { return 2; } }\n#undef inline\nnamespace a { constexpr int g(long) { return 1; } static_assert(b::legacy::g(0) == 2); }\n";
    let files = [("dep/o.h", dep_middle), ("a.cpp", a)];
    let (om, rm) = ("namespace a::inline b::legacy", "namespace a::inline acme::legacy");
    old_image_fails("v-pos-middle", &files, None, om, rm, "no member named 'legacy'");
    let rb = rr("a::b", "a::acme");
    assert_plain_reopening_refused(
        "v-pos-middle",
        &rb,
        &files,
        None,
        "a.cpp:3:1",
        "a::legacy::g(int)",
    );
}

#[test]
fn hc1_h6_a_first_declaration_read_plain_against_an_inline_flag_refuses() {
    // Re-check h's HC1 (probe `h6`): `#define namespace namespace a::inline` in a
    // header makes the first declaration `namespace legacy` inline, its text read
    // `Plain`; a plain `a::acme` is in a dependency. Read `Plain` and trusted, it
    // renames to `namespace a::inline acme`, which reopens a non-inline namespace as
    // inline. Fix round 7's record check refused it (only one way: the mutant that
    // checks only an `Inline` reading against a plain flag let it through); from
    // round 8 the macro check refuses it first, and the lib test's
    // `fr8-record-later` row and `fr8_every_declaration_s_reading_is_checked_…`
    // keep the record check two-way.
    let dep = "#pragma once\nnamespace a { namespace acme {} }\n";
    let kw = "#pragma once\n#define namespace namespace a::inline\n";
    let a = "#include \"dep/o.h\"\n#include \"kw.h\"\nnamespace legacy { constexpr int g() { return 2; } }\n#undef namespace\n";
    let files = [("dep/o.h", dep), ("kw.h", kw), ("a.cpp", a)];
    let reopened = "non-inline namespace cannot be reopened as inline";
    old_image_fails("h6", &files, None, "namespace legacy", "namespace acme", reopened);
    assert_a1_refused("h6", &rr("a::legacy", "a::acme"), &files, None, "a.cpp:3:1", "a::g()");
}

#[test]
fn fr8_every_declaration_s_reading_is_checked_against_the_entity_s_flag() {
    // Ruling 1(b): a plain reopening of an inline root reads `Unclear` (its reading
    // disagrees with `NamespaceData::INLINE`), not only on a first declaration. Under
    // a multi-component `--to`, SF-C1 and WD2 do not apply and `nested_opening`
    // refused alone; the record check adds `inline_mismatch` at every opening of
    // the root, with the same pins. It kills the mutants "record check on the first
    // declaration only" and "record check one way" (re-check h's H1).
    // WP-193 package K1: `--to acme::v2` is refused at the rule; under `--to acme`
    // the plain reopening (recorded plain by Kiln from WP-298) refuses
    // `inline_mismatch` for every opening of the root, with its own pins
    // (`inline_unknown` from package K1 to WP-298).
    let r = rr("legacy", "acme");
    let a = "inline namespace legacy { constexpr int f() { return 1; } }\nnamespace legacy { constexpr int g(int) { return 2; } }\nconstexpr int g(long) { return 1; }\nstatic_assert(g(0) == 2);\n";
    let files = [("a.cpp", a)];
    let lp = pin_loop("fr8-1b-plain-reopen", &r, "", &files, None);
    // WP-249 FR1: `g(0)` reaches `legacy::g(int)` through the inline root (R4).
    assert_refused_then_r4(
        "fr8-1b-plain-reopen",
        &lp,
        &[
            "refuse(inline_mismatch) a.cpp:1:1 pin legacy::f()",
            "refuse(inline_mismatch) a.cpp:2:1 pin legacy::g(int)",
        ],
        &[("a.cpp:4:15", Some("legacy::g(int)"))],
        &files,
        None,
    );
    // The inline opening in a dependency.
    let dep = "#pragma once\ninline namespace legacy { constexpr int f() { return 1; } }\n";
    let a = "#include \"dep/o.h\"\nnamespace legacy { constexpr int g(int) { return 2; } }\nconstexpr int g(long) { return 1; }\nstatic_assert(g(0) == 2);\n";
    let files = [("dep/o.h", dep), ("a.cpp", a)];
    let lp = pin_loop("fr8-1b-plain-reopen-dep", &r, "", &files, None);
    assert_refused_then_r4(
        "fr8-1b-plain-reopen-dep",
        &lp,
        &["refuse(inline_mismatch) a.cpp:2:1 pin legacy::g(int)"],
        &[("a.cpp:4:15", Some("legacy::g(int)"))],
        &files,
        None,
    );
    let lp = pin_loop("fr8-1b-plain-reopen-dep-multi", &rr("legacy", "acme::v2"), "", &files, None);
    assert_to_tail("fr8-1b-plain-reopen-dep-multi", &lp);
}

#[test]
fn fr8_over_refusals_a_word_of_the_run_named_like_a_macro() {
    // Openings the macro check refused although the reading would be right: the
    // macro is function-like (not expanded before `legacy` or `::`), expands to
    // itself, is undefined before the opening or defined after it. Each refused
    // `inline_mismatch` in fix round 8, then `inline_unknown` from WP-193 package
    // K1 (an extension of an inline entity). From WP-298 Kiln records each opening
    // written `inline` (`Ast::written_inline`; the dependency's too): each renames
    // in one round, `a::inline acme`, and `g(0)` in `a`, requalified, still calls
    // `g(int)` (the `static_assert` compiles).
    let ra = rr("a::legacy", "a::acme");
    let use_a = "namespace a { static_assert(g(0) == 2); }\n";
    for (t, before, after) in [
        ("fr8-over-fnlike-inline", "#define inline(x) x\n", "#undef inline\n"),
        ("fr8-over-self-inline", "#define inline inline\n", "#undef inline\n"),
        ("fr8-over-undef-before", "#define inline\n#undef inline\n", ""),
        ("fr8-over-defined-after", "", "#define inline\n#undef inline\n"),
        ("fr8-over-self-component", "#define a a\n", "#undef a\n"),
        ("fr8-over-fnlike-component", "#define a(x) x\n", "#undef a\n"),
    ] {
        let a = format!(
            "#include \"dep/o.h\"\n{before}namespace a::inline legacy {G_INT}\n{after}{use_a}"
        );
        let files = [("dep/o.h", DEP_A_INLINE_LEGACY), ("a.cpp", a.as_str())];
        let lp = probe(t, &ra, "", &files, None);
        assert_converged(t, &lp, None);
        assert_eq!((lp.rounds, &lp.refusals[0]), (1, &BTreeSet::new()), "{t}");
        // The use is requalified to the moved `g`.
        let want = a
            .replace("inline legacy {", "inline acme {")
            .replace("static_assert(g(0)", "static_assert(::a::acme::g(0)");
        assert_eq!(post(&lp, "a.cpp"), want, "{t}");
    }
    // A macro named `namespace` (expanding to itself) in a dependency header: an
    // over-refusal until fix round 9; from WP-193 package K1 the entity is
    // non-inline, the opening is written plain, and it renames.
    let dep = "#pragma once\n#define namespace namespace\n";
    let a = format!("#include \"dep/kw.h\"\nnamespace legacy {{ {G2} }}\n");
    let files = [("dep/kw.h", dep), ("a.cpp", a.as_str())];
    let lp = probe("fr8-over-self-namespace", &rule(), "", &files, None);
    assert_converged("fr8-over-self-namespace", &lp, None);
    assert_eq!(post(&lp, "a.cpp"), a.replace(" legacy {", " acme {"));
}

#[test]
fn hc2_q4_a_wrapped_opening_refuses_crossing() {
    // Re-check h's HC2 (probe `q4_crossing_wrap_with_use`): an opening whose name is
    // a macro argument of a variadic wrapper reads `Plain` (the run is spelled
    // `namespace `) and refuses `crossing` from the tier-1 site, pinning its movers;
    // the use after the block keeps compiling. It kills re-check h's mutant C1 (the
    // tier-1 branch always keeps, which leaves the block silently unmigrated).
    // From WP-193 package K3 the fold refuses first: the name, a macro argument, is
    // not spelled at the offset, so `macro_body` (`kiln/token-uses`), same pins.
    let a = "#define WRAP(...) __VA_ARGS__\nWRAP(namespace legacy { constexpr int g() { return 2; } })\nstatic_assert(legacy::g() == 2);\n";
    let files = [("a.cpp", a)];
    let lp = pin_loop("q4-crossing-wrap", &rule(), "", &files, None);
    let refused = "refuse(macro_body) a.cpp:2:1 pin legacy::g()";
    assert_refused_then_kept("q4-crossing-wrap", &lp, &[refused], &files, None);
}

// ---------------------------------------------------------------------------
// WP-193 fix round 9: re-check i's WA-I1 (`docs/wp/WP-193.md` "Fix round 9"). The
// bug class: a byte reading of the opening trusted where nothing checks it against
// Kiln's record; this instance, "the same `FileId` taken to mean the same text
// instance". A header included twice has one `FileId`, so a run from a first token
// spelled in a `#define` body read in the first inclusion to a name in the second
// joined text that is not the opening's tokens. `opening_run` now takes a run only
// when Kiln puts both ends in one buffer range (one inclusion).

/// The dependency's inline `a::a::legacy` (the first declaration), with `a::a`
/// inline too.
const I1_DEP: &str = "#pragma once\nnamespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }\n";
/// `b.h`: line 1 `X a::` expands the `X` that line 2 defines in an earlier
/// inclusion, so in the second inclusion the opening is `namespace a::inline
/// a::legacy`, with `legacy` written plain. The run from the `#define` body
/// (first inclusion) to line 3's `legacy` (second) is `namespace a::inline\n`.
const I1D_B: &str =
    "X a::\n#define X namespace a::inline\nlegacy { constexpr int g(int) { return 2; } }\n";
/// The global-like overload `a::a::g(long)` that `g(0)` finds once `legacy` is
/// renamed to a plain namespace.
const I1_USE: &str =
    "namespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n";
/// The first inclusion is a class head (`struct S : a::legacy {`), so no other
/// view has an opening at `b.h`'s text and the fold does not refuse
/// `include_split`.
const I1F_FIRST: &str = "namespace other { struct a { struct legacy {}; struct acme {}; };\n#define X struct S :\n#include \"b.h\"\n; }\n";

#[test]
fn wa_i1_a_run_across_two_inclusions_of_one_header_refuses() {
    let ra = rr("a::a::legacy", "a::a::acme");
    let (open, renamed) = ("\nlegacy {", "\nacme {");
    // `i1f`: before the fix, round 1 renamed `b.h`'s `legacy` and `g(0)` chose
    // `a::a::g(long)`.
    let a = format!("#include \"dep/o.h\"\n{I1F_FIRST}#include \"b.h\"\n{I1_USE}");
    let files = [("dep/o.h", I1_DEP), ("b.h", I1D_B), ("a.cpp", a.as_str())];
    old_image_fails("i1f", &files, None, open, renamed, STATIC_ASSERT);
    // The opening is recorded plain (`inline_mismatch`; `inline_unknown` from
    // WP-193 package K1 to WP-298), and `struct a::acme` bears the written
    // component (`to_ambiguous`).
    assert_i1_refused("i1f", &ra, &files, None, "a.cpp:7:68");
    // `i1g`: the first declaration owned and kept by `stay`.
    let a = format!(
        "namespace a {{ inline namespace a {{ inline namespace legacy {{ constexpr int f() {{ return 1; }} }} }} }}\n{I1F_FIRST}#include \"b.h\"\n{I1_USE}"
    );
    let files = [("b.h", I1D_B), ("a.cpp", a.as_str())];
    old_image_fails("i1g", &files, None, open, renamed, STATIC_ASSERT);
    let lp = pin_loop("i1g", &ra, "stay a::f()\n", &files, None);
    let r4 = [("a.cpp:7:68", Some("a::g(int)"))];
    assert_refused_then_r4("i1g", &lp, &I1_REFUSED, &r4, &files, None);
    // `i1h`: a plain, non-inline root. The first inclusion's `legacy` is the base
    // class `other::legacy`; the rename edited that text too and changed the base.
    let b = "X\n#define X namespace\nlegacy { constexpr int g() { return 2; } }\n";
    let a = "namespace other { struct legacy {}; struct acme {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n";
    let files = [("b.h", b), ("a.cpp", a)];
    old_image_fails("i1h", &files, None, open, renamed, STATIC_ASSERT);
    // WP-193 package K1: `legacy` is not inline; `struct other::acme` refuses.
    // Package K2: the first inclusion reads the opening as a base clause
    // (`include_split`).
    let lp = pin_loop("i1h", &rule(), "", &files, None);
    let refused = [
        "refuse(include_split) b.h:1:1 pin legacy::g()",
        "refuse(to_ambiguous) b.h:1:1 pin legacy::g()",
    ];
    assert_refused_then_kept("i1h", &lp, &refused, &files, None);
}

/// What WA-I1's shapes refuse from WP-193 package K1.
/// From package K2 the reading guard refuses them too (`include_split`): the
/// first inclusion lexes `b.h`'s opening text and records no opening there.
const I1_REFUSED: [&str; 3] = [
    "refuse(include_split) b.h:1:1 pin a::g(int)",
    "refuse(inline_mismatch) b.h:1:1 pin a::g(int)",
    "refuse(to_ambiguous) b.h:1:1 pin a::g(int)",
];

/// The use of `g` at `r4` reaches `a::g(int)` through the inline root unwritten:
/// R4 `inline_view` until KR-5 (WP-249 FR1).
fn assert_i1_refused(name: &str, r: &MigrateRule, files: &[(&str, &str)], obs: Obs<'_>, r4: &str) {
    let lp = pin_loop(name, r, "", files, obs);
    assert_refused_then_r4(name, &lp, &I1_REFUSED, &[(r4, Some("a::g(int)"))], files, obs);
}

#[test]
fn wa_i1_variants_three_inclusions_two_observers_and_include_next() {
    // The implementer's variants of WA-I1 (fix round 9) that converged in round 1
    // before the fix to an image whose `static_assert` fails; each refused
    // `inline_mismatch` at `b.h:1:1` from fix round 9 (`inline_unknown` from WP-193
    // package K1 to WP-298), with `to_ambiguous` there, keeping the pre-image.
    let ra = rr("a::a::legacy", "a::a::acme");
    let (open, renamed) = ("\nlegacy {", "\nacme {");
    // Three inclusions: two class heads, then the opening; the run reads the second
    // inclusion's `#define` body.
    let second = "namespace other2 { struct a { struct legacy {}; struct acme {}; };\n#undef X\n#define X struct S2 :\n#include \"b.h\"\n; }\n";
    let a = format!("#include \"dep/o.h\"\n{I1F_FIRST}{second}#include \"b.h\"\n{I1_USE}");
    let files = [("dep/o.h", I1_DEP), ("b.h", I1D_B), ("a.cpp", a.as_str())];
    old_image_fails("v-three-inclusions", &files, None, open, renamed, STATIC_ASSERT);
    assert_i1_refused("v-three-inclusions", &ra, &files, None, "a.cpp:12:68");
    // Two observers: one has only the class head, the other the opening across
    // two inclusions.
    let a = I1F_FIRST.to_owned();
    let b = format!("#include \"dep/o.h\"\n{I1F_FIRST}#include \"b.h\"\n{I1_USE}");
    let files = [("dep/o.h", I1_DEP), ("b.h", I1D_B), ("a.cpp", a.as_str()), ("b.cpp", b.as_str())];
    old_image_fails("v-two-observers", &files, None, open, renamed, STATIC_ASSERT);
    assert_i1_refused("v-two-observers", &ra, &files, None, "b.cpp:7:68");
    // The second inclusion through `#include_next` (in the main file it acts as
    // `#include`).
    let a = format!("#include \"dep/o.h\"\n{I1F_FIRST}#include_next \"b.h\"\n{I1_USE}");
    let files = [("dep/o.h", I1_DEP), ("b.h", I1D_B), ("a.cpp", a.as_str())];
    old_image_fails("v-include-next", &files, None, open, renamed, STATIC_ASSERT);
    assert_i1_refused("v-include-next", &ra, &files, None, "a.cpp:7:68");
}

#[test]
fn wa_i1_d_both_inclusions_opening_at_one_text_refuses_include_split() {
    // Re-check i's control `i1d`: both inclusions of `b.h` open a namespace at its
    // text (`namespace z::a::legacy` and `namespace a::inline a::legacy`), and the
    // fold refuses `include_split` (the views disagree). From fix round 9 the
    // second inclusion's opening reads `Unclear` too (`inline_mismatch`;
    // `inline_unknown` from WP-193 package K1 to WP-298, Kiln records it plain).
    let a = format!(
        "#include \"dep/o.h\"\n#define X namespace z::\n#include \"b.h\"\n#include \"b.h\"\n{I1_USE}"
    );
    let files = [("dep/o.h", I1_DEP), ("b.h", I1D_B), ("a.cpp", a.as_str())];
    let lp = pin_loop("i1d", &rr("a::a::legacy", "a::a::acme"), "", &files, None);
    assert_refused_then_r4(
        "i1d",
        &lp,
        &[
            "refuse(include_split) b.h:1:1 pin a::g(int)",
            "refuse(inline_mismatch) b.h:1:1 pin a::g(int)",
        ],
        // WP-249 FR1: `g(0)` reaches `a::g(int)` through the inline root (R4).
        &[("a.cpp:5:68", Some("a::g(int)"))],
        &files,
        None,
    );
}

// ---------------------------------------------------------------------------
// WP-193 re-check j, WA-J1 (a `#define` inside a macro's arguments: the argument
// `X a::` is pre-expanded after the whole list is read, so `X` takes the
// definition spelled later in it) and WA-J5 (the same shape in a dependency's
// reopening). Fix round 9's reader read the opening `Inline`; package K1 read no
// text (`inline_unknown`, to WP-298). From WP-298 Kiln records `legacy` written
// plain (`X` takes the later `namespace a::inline`, so the `inline` is the second
// `a`'s): `inline_mismatch`.

const J_DEP: &str = "#pragma once\nnamespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }\n";
const J_USE: &str =
    "namespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n";

#[test]
fn wa_j1_a_define_in_macro_arguments_refuses_inline_mismatch() {
    let r = rr("a::a::legacy", "a::a::acme");
    let (open, renamed) = ("\nlegacy {", "\nacme {");
    // `j1`: one inclusion, the invocation in the main file.
    let a = format!(
        "#include \"dep/o.h\"\n#define F(...) __VA_ARGS__\nF(X a::\n#define X namespace a::inline\nlegacy {{ constexpr int g(int) {{ return 2; }} }})\n{J_USE}"
    );
    let files = [("dep/o.h", J_DEP), ("a.cpp", a.as_str())];
    old_image_fails("j1", &files, None, open, renamed, STATIC_ASSERT);
    // (WP-193 package K3: the name is a macro argument, `macro_body` beside it.)
    let lp = pin_loop("j1", &r, "", &files, None);
    let refused = [
        "refuse(inline_mismatch) a.cpp:3:1 pin a::g(int)",
        "refuse(macro_body) a.cpp:3:1 pin a::g(int)",
    ];
    // WP-249 FR1: `g(0)` reaches `a::g(int)` through the inline root (R4).
    let r4 = [("a.cpp:6:68", Some("a::g(int)"))];
    assert_refused_then_r4("j1", &lp, &refused, &r4, &files, None);
    // `j1c`: the whole invocation in a header.
    let b = "#define F(...) __VA_ARGS__\nF(X a::\n#define X namespace a::inline\nlegacy { constexpr int g(int) { return 2; } })\n";
    let a = format!("#include \"dep/o.h\"\n#include \"b.h\"\n{J_USE}");
    let files = [("dep/o.h", J_DEP), ("b.h", b), ("a.cpp", a.as_str())];
    old_image_fails("j1c", &files, None, open, renamed, STATIC_ASSERT);
    let lp = pin_loop("j1c", &r, "", &files, None);
    let refused = [
        "refuse(inline_mismatch) b.h:2:1 pin a::g(int)",
        "refuse(macro_body) b.h:2:1 pin a::g(int)",
    ];
    let r4 = [("a.cpp:3:68", Some("a::g(int)"))];
    assert_refused_then_r4("j1c", &lp, &refused, &r4, &files, None);
}

#[test]
fn wa_j5_a_dependency_reopening_spelled_in_macro_arguments_refuses() {
    // `j5`: the first declaration is owned and renamed; the dependency's reopening
    // (never renamed) is plain in effect, so renaming the owned one leaves the
    // reopening the first declaration of a non-inline `a::a::legacy`, and `g(0)`
    // picks `g(long)`. `j5c` (the reopening written plainly) refuses the same.
    let r = rr("a::a::legacy", "a::a::acme");
    let a = "namespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }\n#include \"dep/m.h\"\nnamespace a::a { constexpr int g(long) { return 1; } static_assert(g(0) == 2); }\n";
    let (open, renamed) = ("inline namespace legacy {", "inline namespace acme {");
    for (t, m) in [
        (
            "j5",
            "#define F(...) __VA_ARGS__\nF(X a::\n#define X namespace a::inline\nlegacy { constexpr int g(int) { return 2; } })\n",
        ),
        ("j5c", "namespace a::inline a::legacy { constexpr int g(int) { return 2; } }\n"),
    ] {
        let files = [("dep/m.h", m), ("a.cpp", a)];
        old_image_fails(t, &files, None, open, renamed, STATIC_ASSERT);
        // WP-249 FR1: `g(0)` reaches the dependency's `a::a::legacy::g(int)` through
        // the inline root (R4); nothing on its route moves, so `pin none` at once.
        let lp = pin_loop(t, &r, "", &files, None);
        let refused = "refuse(inline_mismatch) a.cpp:1:36 pin a::f()";
        let r4 = [("a.cpp:3:68", Some("none"))];
        assert_refused_then_r4(t, &lp, &[refused], &r4, &files, None);
    }
}

/// Re-check j's `j7`: a module image makes the preprocessing record `IMPORTED`
/// (its macros are not listed), so [`slip_kiln::openings::macro_clear`] cannot
/// rule out a macro named `acme` (cause `kiln/macro-state`) and every renamed
/// opening refuses `to_ambiguous`, end to end. Fix round 9 left this gap open.
#[test]
fn wa_j7_an_imported_record_refuses_to_ambiguous_end_to_end() {
    let dir = case_scratch::Scratch::from_root(common::work_root, "k1-j7-pcm").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("m.cppm");
    std::fs::write(&src, "export module m;\nexport int v = 42;\n").unwrap();
    let pcm = dir.join("m.pcm");
    slip_kiln::tree::run_kiln(&[
        "-std=c++20",
        "-fkiln-bmi-image",
        "-fkiln-reproducible-time",
        "--precompile",
        src.to_str().unwrap(),
        "-o",
        pcm.to_str().unwrap(),
    ])
    .expect("the module image");
    let fm = format!("-fmodule-file=m={}", pcm.to_str().unwrap());
    let cases: &[(&str, &str, &str, &str, &str)] = &[
        (
            "j7-plain",
            "legacy",
            "acme",
            "import m;\nnamespace legacy { int f() { return v; } }\n",
            "legacy::f()",
        ),
        (
            "j7-inline",
            "legacy",
            "acme",
            "import m;\ninline namespace legacy { int f() { return v; } }\n",
            "legacy::f()",
        ),
        (
            "j7-nested",
            "a::legacy",
            "a::acme",
            "import m;\nnamespace a::inline legacy { int f() { return v; } }\n",
            "a::f()",
        ),
    ];
    for (t, from, to, a, pin) in cases {
        let obs: &[(&str, &[&str])] = &[("a.cpp", &["-fkiln-bmi-image", fm.as_str()])];
        let rule = MigrateRule::parse(from, to).unwrap();
        let res = run_inline_case(t, rule, "", &[("a.cpp", a)], &[], "verified", &[], Some(obs))
            .unwrap_or_else(|e| panic!("{t}: {e}"));
        assert_eq!(res.fold_error, None, "{t}");
        // Package K2: importing a named module leaves the record an IMPORTED gap
        // (194 re-check f, item 3), so `a.cpp`'s reading is opaque and the guard
        // refuses too (`include_split`, cause `kiln/per-inclusion-reading`).
        assert_eq!(
            res.rendered_refusals,
            BTreeSet::from([
                format!("refuse(include_split) a.cpp:2:1 pin {pin}"),
                format!("refuse(to_ambiguous) a.cpp:2:1 pin {pin}"),
            ]),
            "{t}"
        );
        assert_eq!(res.actual_post["a.cpp"], a.as_bytes(), "{t}: a.cpp was edited");
    }
}

/// Review 298 N-1: the fail-closed arm of the K37 `inline_mismatch` rule
/// (`relocate/blocks.rs`). A namespace declaration that comes from a module
/// image has no `NamespaceDef` (Kiln records namespace definitions it parses),
/// so `openings::written_inline` answers `None` for it, and an inline root
/// with such a declaration refuses `inline_mismatch` although this unit's own
/// opening is written `inline` (not known how the image's is written). Kills
/// the mutant "`!= Some(Inline)` → `== Some(Plain)`" (R7).
#[test]
fn n1_an_imported_declaration_without_a_record_refuses_inline_mismatch() {
    let dir = case_scratch::Scratch::from_root(common::work_root, "k37-n1-pcm").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("m.cppm");
    std::fs::write(&src, "export module m;\nexport inline namespace legacy { int v = 42; }\n")
        .unwrap();
    let pcm = dir.join("m.pcm");
    slip_kiln::tree::run_kiln(&[
        "-std=c++20",
        "-fkiln-bmi-image",
        "-fkiln-reproducible-time",
        "--precompile",
        src.to_str().unwrap(),
        "-o",
        pcm.to_str().unwrap(),
    ])
    .expect("the module image");
    let fm = format!("-fmodule-file=m={}", pcm.to_str().unwrap());
    let a = "import m;\ninline namespace legacy { int f() { return v; } }\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-fkiln-bmi-image", fm.as_str()])];
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    // `dep` links to the module's directory, so `m.cppm` is listed read-only.
    let link = dir.to_str().unwrap();
    let files = [("dep/@@dirlink", link), ("a.cpp", a)];
    let res = run_inline_case("n1-imported", rule, "", &files, &[], "verified", &[], Some(obs))
        .unwrap_or_else(|e| panic!("n1-imported: {e}"));
    assert_eq!(res.fold_error, None);
    assert_eq!(
        res.rendered_refusals,
        BTreeSet::from([
            "refuse(include_split) a.cpp:2:1 pin legacy::f()".to_owned(),
            "refuse(inline_mismatch) a.cpp:2:1 pin legacy::f()".to_owned(),
            "refuse(to_ambiguous) a.cpp:2:1 pin legacy::f()".to_owned(),
        ])
    );
    assert_eq!(res.actual_post["a.cpp"], a.as_bytes(), "a.cpp was edited");
}

// ---------------------------------------------------------------------------
// WP-193 package K1, WA-K1: the renamed name token of a namespace opening is
// read, by another inclusion or another observer of the same header text, as
// the name of a class. Fix round 9's reader refused R1, R2b, R5, R6 and R7
// incidentally (a macro word or a `#` in the opening's run); package K1 reads
// no text, and the fold compared only readings that record a block at an
// offset, so the rename converged and the class was renamed with it (R8, a
// macro named `namespace` in the other observer, converged before K1 too).
// Package K2 closes the class with the reading guard (design note of
// 2026-11-30): every reading of the file (`ReadingFact`, fact kind 33) must
// skip the block's text or record the opening at its offset with the tuple
// every other reading records, or the root block refuses `include_split`.

const WA_K1_TRAIT: &str = "template <class T> constexpr bool has = requires { typename T::legacy; };\nconstexpr int pick = has<Outer> ? 1 : 2;\nstatic_assert(pick == 1);\n";

/// One WA-K1 shape: its tag and its files (every `.cpp` an observer).
struct WaK1 {
    tag: &'static str,
    files: Vec<(&'static str, String)>,
}

impl WaK1 {
    fn files(&self) -> Vec<(&str, &str)> {
        self.files.iter().map(|(p, t)| (*p, t.as_str())).collect()
    }
}

/// The six WA-K1 shapes: R2b, R5, R1 (one observer, two inclusions) and R6,
/// R7, R8 (two observers, one inclusion each).
fn wa_k1_cases() -> Vec<WaK1> {
    let k = |tag, files: &[(&'static str, &str)]| WaK1 {
        tag,
        files: files.iter().map(|(p, t)| (*p, (*t).to_owned())).collect(),
    };
    let outer = |def: &str, undef: &str| {
        format!("struct Outer {{\n{def}\n#include \"b.h\"\n;\n{undef}}};\n{WA_K1_TRAIT}")
    };
    let cond = "#ifdef AS_CLASS\nstruct\n#else\nnamespace\n#endif\nlegacy { static constexpr int g() { return 2; } }\n";
    vec![
        // R2b: the keyword from a macro redefined between the two inclusions.
        k(
            "wa-k1-r2b",
            &[
                (
                    "b.h",
                    "X\n#define X namespace\nlegacy { static constexpr int g() { return 2; } }\n",
                ),
                (
                    "a.cpp",
                    &format!(
                        "struct Outer {{\n#define X struct\n#include \"b.h\"\n;\n}};\n#undef X\n#define X namespace\n#include \"b.h\"\n{WA_K1_TRAIT}"
                    ),
                ),
            ],
        ),
        // R5: no macro: a conditional picks the keyword for each inclusion.
        k(
            "wa-k1-r5",
            &[
                ("b.h", cond),
                (
                    "a.cpp",
                    &format!(
                        "struct Outer {{\n#define AS_CLASS\n#include \"b.h\"\n;\n}};\n#undef AS_CLASS\n#include \"b.h\"\n{WA_K1_TRAIT}"
                    ),
                ),
            ],
        ),
        // R1 (re-check i's `i1h` without `acme`): the first inclusion's `legacy`
        // is a base class.
        k(
            "wa-k1-r1",
            &[
                ("b.h", "X\n#define X namespace\nlegacy { constexpr int g() { return 2; } }\n"),
                (
                    "a.cpp",
                    "namespace other { struct legacy {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n",
                ),
            ],
        ),
        // R6: a conditional, one inclusion in each observer.
        k(
            "wa-k1-r6",
            &[
                ("b.h", cond),
                ("a.cpp", &outer("#define AS_CLASS", "")),
                ("c.cpp", "#include \"b.h\"\n"),
            ],
        ),
        // R7: the keyword from a macro each observer defines its own way.
        k(
            "wa-k1-r7",
            &[
                ("b.h", "X legacy { static constexpr int g() { return 2; } }\n"),
                ("a.cpp", &outer("#define X struct", "")),
                ("c.cpp", "#define X namespace\n#include \"b.h\"\n"),
            ],
        ),
        // R8: the opening is clean text; the other observer reads it as a class
        // through a macro named `namespace`.
        k(
            "wa-k1-r8",
            &[
                ("b.h", "namespace legacy { static constexpr int g() { return 2; } }\n"),
                ("a.cpp", &outer("#define namespace struct", "#undef namespace\n")),
                ("c.cpp", "#include \"b.h\"\n"),
            ],
        ),
    ]
}

/// The observers of `files` as `verify_cli` takes them: every `.cpp`.
fn cpp_observers<'a>(files: &[(&'a str, &str)]) -> Vec<(&'a str, &'static [&'static str])> {
    files
        .iter()
        .filter(|(p, _)| std::path::Path::new(p).extension().is_some_and(|e| e == "cpp"))
        .map(|(p, _)| (*p, &[][..]))
        .collect()
}

/// Writes `image` under `root/<dir>` and returns that directory.
fn write_tree(
    root: &std::path::Path,
    dir: &str,
    image: &BTreeMap<String, Vec<u8>>,
) -> std::path::PathBuf {
    let d = root.join(dir);
    let _ = std::fs::remove_dir_all(&d);
    for (rel, bytes) in image {
        let p = d.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
    }
    common::migrate_driver::dirlinks(&d, image);
    d
}

/// `slip verify` on `post` against `files` as the pre-image, rule `legacy =>
/// acme`, no `kept` line.
/// `slip verify` on `post` against `files`, declaring the rename and `kept`
/// (`kept <entity>` lines, `spec/verify.md` §2.3) as the stayers of the image.
fn verify_wa_k1(
    tag: &str,
    files: &[(&str, &str)],
    post: &BTreeMap<String, Vec<u8>>,
    kept: &str,
) -> (case_scratch::Scratch, common::verify_cli_part2::Outcome) {
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let root =
        case_scratch::Scratch::from_root(common::work_root, &format!("{tag}-verify")).unwrap();
    let pre_dir = write_tree(&root, "pre", &pre);
    let post_dir = write_tree(&root, "post", post);
    let obs = cpp_observers(files);
    let img = common::verify_cli_part2::Image {
        pre: &pre_dir,
        post: &post_dir,
        observers: &obs,
        declared: &format!("relocate legacy => :: acme\n{kept}"),
        kept_keys: &[],
        std: "c++20",
    };
    let outcome = common::verify_cli_part2::verify_image(&root.join("work"), &img);
    (root, outcome)
}

/// The image K1 wrote for each WA-K1 shape (step 0 of package K2): `b.h`'s
/// opening renamed, every other file as it was.
fn wa_k1_naive(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .map(|(p, t)| {
            let t = if *p == "b.h" { t.replacen("legacy {", "acme {", 1) } else { (*t).to_owned() };
            ((*p).to_owned(), t.into_bytes())
        })
        .collect()
}

/// `files` without the assertions that make a wrong image fail to compile, so
/// only `slip verify`'s class keys can tell.
fn wa_k1_without_asserts(files: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    files
        .iter()
        .map(|(p, t)| {
            let t = t
                .replace("static_assert(pick == 1);\n", "")
                .replace("; static_assert(__is_base_of(legacy, S));", ";")
                .replace("static_assert(legacy::g() == 2);\n", "");
            (*p, t)
        })
        .collect()
}

/// Each WA-K1 shape refuses `include_split` at `b.h`'s opening in round 1 (the
/// reading guard: a reading lexes the opening's text and records no opening
/// there), the pinned run keeps every file as it was in round 2, clang accepts
/// every view, and `slip verify` accepts the kept image.
fn wa_k1_refuses(case: &WaK1, want: &[&str]) {
    let files = case.files();
    let lp = pin_loop(case.tag, &rule(), "", &files, None);
    assert_refused_then_kept(case.tag, &lp, want, &files, None);
    let post = &lp.last.as_ref().unwrap().actual_post;
    // The cured image keeps the pinned function where it was.
    let (_verify_scratch, verdict) =
        verify_wa_k1(&format!("{}-cured", case.tag), &files, post, "kept legacy::g()\n");
    match verdict {
        common::verify_cli_part2::Outcome::Rejected(why) => {
            panic!("{}: verify rejects the kept image: {why}", case.tag)
        }
        common::verify_cli_part2::Outcome::Skipped(why) => {
            eprintln!("{}: verify skipped: {why}", case.tag);
        }
        common::verify_cli_part2::Outcome::Verified => {}
    }
}

/// R2b, R5 and R1: one observer, two inclusions of `b.h`, one reading the
/// opening's text as a class (or a base clause) and one as a namespace.
#[test]
fn wa_k1_a_class_in_one_inclusion_and_a_namespace_in_another() {
    let cases = wa_k1_cases();
    let want: [(&str, &[&str]); 3] = [
        ("wa-k1-r2b", &["refuse(include_split) b.h:1:1 pin legacy::g()"]),
        ("wa-k1-r5", &["refuse(include_split) b.h:4:1 pin legacy::g()"]),
        ("wa-k1-r1", &["refuse(include_split) b.h:1:1 pin legacy::g()"]),
    ];
    for (tag, w) in want {
        wa_k1_refuses(cases.iter().find(|c| c.tag == tag).unwrap(), w);
    }
}

/// R6, R7 and R8: two observers, one inclusion each (R8: the opening is clean
/// text, read as a class through a macro named `namespace`).
#[test]
fn wa_k1_a_class_in_one_observer_and_a_namespace_in_another() {
    let cases = wa_k1_cases();
    let want: [(&str, &[&str]); 3] = [
        ("wa-k1-r6", &["refuse(include_split) b.h:4:1 pin legacy::g()"]),
        ("wa-k1-r7", &["refuse(include_split) b.h:1:1 pin legacy::g()"]),
        ("wa-k1-r8", &["refuse(include_split) b.h:1:1 pin legacy::g()"]),
    ];
    for (tag, w) in want {
        wa_k1_refuses(cases.iter().find(|c| c.tag == tag).unwrap(), w);
    }
}

/// Step 0 of package K2, permanent: `slip verify` rejects the image K1 wrote
/// for each WA-K1 shape, with the shape's assertions (the image fails to
/// compile) and without them (a class key changes: `Outer::legacy` becomes
/// `Outer::acme`). So the class was P1 (loud), never silent. Package K3 adds
/// WA-K3's q2-9 without its assert.
#[test]
fn wa_k1_verify_rejects_the_naive_images() {
    for case in wa_k1_cases() {
        for (tag, owned) in [
            (case.tag.to_owned(), case.files.clone()),
            (format!("{}-noassert", case.tag), wa_k1_without_asserts(&case.files)),
        ] {
            let files: Vec<(&str, &str)> = owned.iter().map(|(p, t)| (*p, t.as_str())).collect();
            let (_verify_scratch, verdict) =
                verify_wa_k1(&format!("{tag}-naive"), &files, &wa_k1_naive(&files), "");
            match verdict {
                common::verify_cli_part2::Outcome::Rejected(_) => {}
                common::verify_cli_part2::Outcome::Skipped(why) => {
                    eprintln!("{tag}: verify skipped: {why}");
                }
                common::verify_cli_part2::Outcome::Verified => {
                    panic!("{tag}: verify accepts the naive WA-K1 image")
                }
            }
        }
    } // WA-K3 (review K finding 1): q2-9 without its assert. Verify reports the
    // class keys: `other::legacy` and `other::legacy::g()` removed, `other::acme`
    // and `other::acme::g()` added.
    let files = [
        ("b.h", Q2_9_B),
        ("n1.h", "other { struct\n"),
        ("a.cpp", "#include \"b.h\"\n"),
        ("c.cpp", "#define ALT\n#include \"b.h\"\n"),
    ];
    let (_verify_scratch, verdict) =
        verify_wa_k1("wa-k3-q2-9-noassert-naive", &files, &wa_k1_naive(&files), "");
    match verdict {
        common::verify_cli_part2::Outcome::Rejected(why) => {
            assert!(why.contains("other::legacy") && why.contains("other::acme"), "{why}");
        }
        common::verify_cli_part2::Outcome::Skipped(why) => eprintln!("q2-9: verify skipped: {why}"),
        common::verify_cli_part2::Outcome::Verified => {
            panic!("q2-9: verify accepts the naive image")
        }
    }
}

// ---------------------------------------------------------------------------
// WP-193 re-check g, G-DEP: a spelled call to a `--to` component that no
// declaration in the unit has. The destination class goes to the redesign
// (`docs/wp/WP-193.md` "Redesign", item 1: refuse when any identifier spells a
// `--to` component); these are in its verify set (item 3).
//
// Each test checks first that clang rejects the rename with no refusal
// ("unexpected namespace name 'acme': expected expression"), so `slip verify`
// on that post-image fails loudly, and then asserts the refusal: `to_ambiguous`
// at the opening, pinning the block's movers, with the pre-image kept in round
// 2. Ignored until WP-193 package K1, whose predicate (b) reads Kiln's dependent
// expressions by name.

/// A dependent call `acme(t)` in a dependency's function template after the block.
#[test]
fn g_dep_a_dependent_call_with_no_declaration() {
    let dep = "#pragma once\ntemplate <class T> constexpr int h(T t) { return acme(t); }\n";
    let a = format!("{LG}#include \"dep/o.h\"\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    assert_wf("g1-dependent-no-decl", &rule(), &files, None, "a.cpp:1:1", "legacy::g()");
}

/// The call with explicit template arguments, `acme<int>(t)`.
#[test]
fn g_dep_a_dependent_call_with_template_arguments() {
    let dep = "#pragma once\ntemplate <class T> constexpr int h(T t) { return acme<int>(t); }\n";
    let a = format!("{LG}#include \"dep/o.h\"\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    assert_wf("g1-dependent-no-decl-targs", &rule(), &files, None, "a.cpp:1:1", "legacy::g()");
}

/// The call in owned code after the block.
#[test]
fn g_dep_a_dependent_call_in_owned_code() {
    let a = format!("{LG}template <class T> constexpr int h(T t) {{ return acme(t); }}\n");
    let files = [("a.cpp", a.as_str())];
    assert_wf("g1-dependent-no-decl-owned", &rule(), &files, None, "a.cpp:1:1", "legacy::g()");
}

/// The call in a class template's member function.
#[test]
fn g_dep_a_dependent_call_in_a_class_template_member() {
    let dep = "#pragma once\ntemplate <class T> struct K { static constexpr int f(T t) { return acme(t); } };\n";
    let a = format!("{LG}#include \"dep/o.h\"\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    assert_wf("g1-dependent-no-decl-member", &rule(), &files, None, "a.cpp:1:1", "legacy::g()");
}

/// `--to acme::v2`, with a dependent `v2(t)` inside an existing `acme`: from
/// WP-193 package K1 a `--to` longer than one component past the parent of
/// `--from` is refused at the rule (`to_tail`, `kiln/opening-header`); the
/// one-component form with the dependent call in the parent is
/// [`g_dep_a_dependent_call_in_owned_code`]'s shape one level down.
#[test]
fn g_dep_a_dependent_call_to_an_inner_component() {
    let dep = "#pragma once\nnamespace acme { template <class T> constexpr int h(T t) { return v2(t); } }\n";
    let a = format!("{LG}#include \"dep/o.h\"\n");
    let files = [("dep/o.h", dep), ("a.cpp", a.as_str())];
    let lp = pin_loop("g1-dependent-no-decl-multi", &multi(), "", &files, None);
    assert_to_tail("g1-dependent-no-decl-multi", &lp);
    let r = rr("acme::legacy", "acme::v2");
    let dep = "#pragma once\nnamespace acme { template <class T> constexpr int h(T t) { return v2(t); } }\n";
    let a = "namespace acme { namespace legacy { inline int g() { return 1; } } }\n#include \"dep/o.h\"\n";
    let files = [("dep/o.h", dep), ("a.cpp", a)];
    rename_is_rejected("g1-dependent-no-decl-inner", &files, None, "namespace v2 {");
    let lp = pin_loop("g1-dependent-no-decl-inner", &r, "", &files, None);
    let refused = ["refuse(to_ambiguous) a.cpp:1:18 pin acme::legacy::g()"];
    assert_refused_then_kept("g1-dependent-no-decl-inner", &lp, &refused, &files, None);
}

// ---------------------------------------------------------------------------
// WP-193 package K2: the reading guard (`spec/migrate.md` §4.3). The class: a
// reading that lexes an opening's extent but records no opening there is not
// accounted. Each reading of an owned file (an inclusion, the main file, an
// import or an `#embed`) must skip the block's whole extent in one group, or
// record the opening at its offset with the tuple every other reading records;
// else the root refuses `include_split` pinning its subtree's movers.

/// Design 6: a cross-observer variant of `i1h`, one inclusion in each observer:
/// `a.cpp` reads `b.h`'s opening text as a base clause, `c.cpp` as the opening.
#[test]
fn k2_i1h_across_two_observers_refuses() {
    let b = "X\n#define X namespace\nlegacy { constexpr int g() { return 2; } }\n";
    let a = "namespace other { struct legacy {};\n#define X struct S :\n#include \"b.h\"\n; static_assert(__is_base_of(legacy, S)); }\n";
    let c = "#define X namespace\n#include \"b.h\"\nstatic_assert(legacy::g() == 2);\n";
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
    let lp = pin_loop("k2-i1h-obs", &rule(), "", &files, None);
    let refused = ["refuse(include_split) b.h:1:1 pin legacy::g()"];
    assert_refused_then_kept("k2-i1h-obs", &lp, &refused, &files, None);
}

/// Controls the guard must not refuse: every reading of `b.h` records the
/// opening, or skips its whole extent in one group.
#[test]
fn k2_controls_read_twice_skipped_or_split_by_groups_rename() {
    let cases: [(&str, &str, &str, Option<&str>); 5] = [
        // A header read twice the same way.
        (
            "k2-twice",
            "namespace legacy { int g(); }\n",
            "#include \"b.h\"\n#include \"b.h\"\nnamespace legacy { int g() { return 1; } }\n",
            None,
        ),
        // The opening skipped in one inclusion, read in the other.
        (
            "k2-skip-one",
            "#ifdef ON\nnamespace legacy { int g(); }\n#endif\n",
            "#include \"b.h\"\n#define ON\n#include \"b.h\"\nnamespace legacy { int g() { return 1; } }\n",
            None,
        ),
        // A guard Kiln does not recognise (a declaration after `#endif`),
        // re-entered with its body skipped.
        (
            "k2-guard",
            "#ifndef B_H\n#define B_H 1\nnamespace legacy { int g(); }\n#endif\nextern int b_tail;\n",
            "#include \"b.h\"\n#include \"b.h\"\nnamespace legacy { int g() { return 1; } }\n",
            None,
        ),
        // Two observers with different skipped groups inside the body.
        (
            "k2-body-groups",
            "#pragma once\nnamespace legacy {\n#ifdef X\nconstexpr int gx() { return 1; }\n#else\nconstexpr int gy() { return 2; }\n#endif\n}\n",
            "#define X\n#include \"b.h\"\n",
            Some("#include \"b.h\"\n"),
        ),
        // The opening in an `#elif` group one observer does not evaluate (a
        // group after a taken one is skipped, `NotEvaluated`).
        (
            "k2-elif",
            "#pragma once\n#if defined(A)\nint a_only();\n#elif 1\nnamespace legacy { constexpr int g() { return 1; } }\n#endif\n",
            "#define A\n#include \"b.h\"\n",
            Some("#include \"b.h\"\n"),
        ),
    ];
    for (tag, b, a, c) in cases {
        let mut files = vec![("b.h", b), ("a.cpp", a)];
        if let Some(c) = c {
            files.push(("c.cpp", c));
        }
        let lp = pin_loop(tag, &rule(), "", &files, None);
        assert_converged(tag, &lp, None);
        assert_eq!(lp.rounds, 1, "{tag}: {:?}", lp.refusals);
        assert_eq!(post(&lp, "b.h"), b.replace("namespace legacy", "namespace acme"), "{tag}");
        assert_eq!(post(&lp, "a.cpp"), a.replace("namespace legacy", "namespace acme"), "{tag}");
    }
}

/// Refusals: the opening's header skipped in one observer that lexes its body
/// (the members become `::g` there), and the name token at different places in
/// two readings of one opening offset (design 6).
#[test]
fn k2_a_skipped_header_or_a_moved_name_refuses() {
    let b = "#pragma once\n#ifdef ON\nnamespace legacy {\n#endif\nconstexpr int g() { return 1; }\n#ifdef ON\n}\n#endif\n";
    let a = "#define ON\n#include \"b.h\"\nstatic_assert(legacy::g() == 1);\n";
    let c = "#include \"b.h\"\nstatic_assert(::g() == 1);\n";
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
    let lp = pin_loop("k2-header-skipped", &rule(), "", &files, None);
    let refused = ["refuse(include_split) b.h:3:1 pin legacy::g()"];
    assert_refused_then_kept("k2-header-skipped", &lp, &refused, &files, None);

    let b = "#pragma once\nnamespace\n#ifdef ON\nlegacy\n#else\n  legacy\n#endif\n{ constexpr int g() { return 1; } }\n";
    let c = "#include \"b.h\"\nstatic_assert(legacy::g() == 1);\n";
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
    let lp = pin_loop("k2-name-ranges", &rule(), "", &files, None);
    let refused = ["refuse(include_split) b.h:2:1 pin legacy::g()"];
    assert_refused_then_kept("k2-name-ranges", &lp, &refused, &files, None);
}

/// 194 re-check f, P1-1 (probes q2f, q2g): an owned header some unit `#embed`s
/// is a reading no edit is safe for (the data would change). Kiln's `Embedded`
/// row names no file (ledger row 47), so the unit's every owned file reads
/// opaque: `include_split`, cause `kiln/per-inclusion-reading`.
#[test]
fn k2_an_embedded_owned_header_refuses() {
    let b = "#pragma once\nnamespace legacy { inline int m() { return 1; } }\n";
    let embed = "constexpr unsigned char data[] = {\n#embed \"b.h\"\n};\nstatic_assert(sizeof(data) == 63);\n";
    let refused = ["refuse(include_split) b.h:2:1 pin legacy::m()"];
    // q2f: one unit includes `b.h` and embeds it.
    let a = format!("#include \"b.h\"\n{embed}");
    let files = [("b.h", b), ("a.cpp", a.as_str())];
    let lp = pin_loop("k2-q2f", &rule(), "", &files, None);
    assert_refused_then_kept("k2-q2f", &lp, &refused, &files, None);
    // q2g: one unit embeds it, another includes it.
    let c = "#include \"b.h\"\nint use() { return legacy::m(); }\n";
    let files = [("b.h", b), ("a.cpp", embed), ("c.cpp", c)];
    let lp = pin_loop("k2-q2g", &rule(), "", &files, None);
    assert_refused_then_kept("k2-q2g", &lp, &refused, &files, None);
}

/// Coordinator ruling 1: a namespace whose two ends are in different files
/// (`BEGIN`/`END` headers) records no opening in either; its members fail the
/// fold closed with a named cause (`unit_unknown`). From package K3 the
/// readings give the opening a role row marked incomplete (`spans_inclusions`).
#[test]
fn k2_begin_end_headers_fail_closed() {
    let files = [
        ("begin.h", "namespace legacy {\n"),
        ("end.h", "}\n"),
        ("a.cpp", "#include \"begin.h\"\nconstexpr int g() { return 1; }\n#include \"end.h\"\n"),
    ];
    let lp = pin_loop("k2-begin-end", &rule(), "", &files, None);
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("unit_unknown")
            && e.contains("not within one inclusion of one file")),
        "{:?}",
        lp.end
    );
}

/// 194 re-check f, mutant R2: an opening written by a macro defined in a file
/// read twice. The guard has no block in `m.h` (no opening is written there).
/// Until package K3 the all-movers root renamed through the macro body's vote
/// (WP-175 FR9); from K3 (I-b, ledger row 49) no macro body token is edited
/// until Kiln records its uses: all-movers and mixed both refuse `macro_body`
/// at the invocation, and the pinned run keeps every file.
#[test]
fn k2_r2_a_macro_written_opening_defined_in_a_file_read_twice() {
    let m = "#define BEGIN namespace legacy {\n";
    let a = "#include \"m.h\"\n#include \"m.h\"\nBEGIN constexpr int g() { return 1; } constexpr int h() { return 2; } }\n";
    let files = [("m.h", m), ("a.cpp", a)];
    let lp = pin_loop("k2-r2", &rule(), "", &files, None);
    let refused = ["refuse(macro_body) a.cpp:3:1 pin legacy::g(), legacy::h()"];
    assert_refused_then_kept("k2-r2", &lp, &refused, &files, None);
    let lp = pin_loop("k2-r2-mixed", &rule(), "stay legacy::h()\n", &files, None);
    // WP-252 H-F: the `Mixed` root also refuses `stay_not_honoured`, same pins.
    let refused = [
        "refuse(macro_body) a.cpp:3:1 pin legacy::g()",
        "refuse(stay_not_honoured) a.cpp:3:1 pin legacy::g()",
    ];
    assert_refused_then_kept("k2-r2-mixed", &lp, &refused, &files, None);
}

/// A finding of package K2 (P1, outside the guard's design: design 2's "package
/// G2", token edits outside blocks). The rename of a macro-written opening
/// edited the name token in the macro's definition (WP-175 FR9's body vote);
/// an expansion of that macro which is no opening (stringized, a base clause
/// under a macro named `namespace`, a `using namespace` target, an expansion
/// inside another namespace) reads the same token and records nothing, and no
/// vote counted it. Review K added `q5-nested-expansion` (LLVM's
/// `LLVM_YAML_*` shape) and `q5-qualifier`. From package K3 (I-b, ledger row
/// 46) a macro body token is never edited: each case refuses `macro_body`,
/// `m.h` is kept, and the pinned run converges.
#[test]
fn wa_k2_a_macro_body_token_read_otherwise_refuses() {
    for (tag, files) in &wa_k2_cases() {
        let m = files.iter().find(|(p, _)| *p == "m.h").unwrap().1;
        let lp = pin_loop(tag, &rule(), "", files, None);
        assert!(!lp.refusals.is_empty() && !lp.refusals[0].is_empty(), "{tag}: {:?}", lp.end);
        assert!(
            lp.refusals[0].iter().all(|r| r.starts_with("refuse(macro_body) ")),
            "{tag}: {:?}",
            lp.refusals
        );
        assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "{tag}: {:?}", lp.refusals);
        assert_eq!(post(&lp, "m.h"), m, "{tag}");
        for (f, text) in files {
            assert_eq!(post(&lp, f), *text, "{tag}: {f}");
        }
        image_compiles(tag, &lp, None);
    }
}

/// The WA-K2 shapes: an owned macro writes `namespace legacy {`, and some
/// expansion reads the body token otherwise.
fn wa_k2_cases() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    const M: &str = "#define BEGIN namespace legacy {\n";
    const OPEN: &str = "#include \"m.h\"\nBEGIN constexpr int g() { return 1; } }\n";
    const ONE: &str = "#include \"m.h\"\nBEGIN constexpr int g() { return 1; } }\n#define STR2(x) #x\n#define STR(x) STR2(x)\nstatic_assert(sizeof(STR(BEGIN)) == 19);\n";
    const OTHER: &str = "#include \"m.h\"\n#define STR2(x) #x\n#define STR(x) STR2(x)\nstatic_assert(sizeof(STR(BEGIN)) == 19);\n";
    const CLASS: &str = "struct legacy { static constexpr int v = 1; };\n#define namespace struct S :\n#include \"m.h\"\nBEGIN };\n#undef namespace\nstatic_assert(S::v == 1);\n";
    // LLVM's `LLVM_YAML_IS_SEQUENCE_VECTOR_IMPL` shape: one expansion at file
    // scope, one inside another namespace (`other::legacy`).
    const NESTED_M: &str = "#pragma once\n#define DECL(T) namespace legacy { template <> struct Tr<T> { static constexpr int v = 1; }; }\nnamespace legacy { template <class> struct Tr; }\n";
    const NESTED_A: &str = "#include \"m.h\"\nDECL(int)\n";
    const NESTED_C: &str = "#include \"m.h\"\nnamespace other {\nnamespace legacy { template <class> struct Tr; }\nDECL(long)\n}\nstatic_assert(other::legacy::Tr<long>::v == 1);\n";
    // The body token read as a qualifier in another expansion.
    const QUAL_M: &str = "#define NS legacy\n#define BEGIN namespace NS {\n";
    const QUAL_A: &str = "#include \"m.h\"\nBEGIN inline int g() { return 1; } }\n";
    const QUAL_C: &str = "namespace dep_ns { namespace legacy { inline int g() { return 2; } } }\nusing namespace dep_ns;\n#include \"m.h\"\nint k() { return NS::g(); }\n";
    vec![
        ("wa-k2-str", vec![("m.h", M), ("a.cpp", ONE)]),
        ("wa-k2-str-obs", vec![("m.h", M), ("a.cpp", OPEN), ("c.cpp", OTHER)]),
        ("wa-k2-class", vec![("m.h", M), ("a.cpp", OPEN), ("c.cpp", CLASS)]),
        ("q5-nested-expansion", vec![("m.h", NESTED_M), ("a.cpp", NESTED_A), ("c.cpp", NESTED_C)]),
        ("q5-qualifier", vec![("m.h", QUAL_M), ("a.cpp", QUAL_A), ("c.cpp", QUAL_C)]),
    ]
}

// ---------------------------------------------------------------------------
// WP-193 package K3: the role rows (design revisit 2026-12-01 §3). The class
// review K found reopened (WA-K3): a cross-reading agreement check that
// compares less than the role the edit assumes. K2's (A) accepted any opening
// at the block's offset; (A′) compares each reading's whole role list there
// (components, absolute paths, name ranges, spelled bits, flags, completeness).

/// `b.h`'s opening: `namespace` then, in the other reading, an included file
/// (or a macro) that opens another namespace, so `legacy` at the same bytes is
/// `other::legacy` (a class name in q2-9, a nested namespace in q2-9e).
const Q2_9_B: &str = "namespace\n#ifdef ALT\n#include \"n1.h\"\n#endif\nlegacy { static constexpr int g() { return 2; } }\n#ifdef ALT\n;}\n#endif\n";

/// WA-K3 (review K finding 1): q2-9 (two observers), q2-9e (the other reading
/// opens `other` and nests `legacy` in it) and q2-9f (one unit, two
/// inclusions). Each refuses `include_split` at `b.h:1:1` pinning
/// `legacy::g()`, converges in 2 rounds with `b.h` unchanged, and clang accepts
/// every view.
#[test]
fn wa_k3_an_opening_of_another_namespace_at_the_offset_refuses() {
    let n1 = "other { struct\n";
    let b3 = "namespace\n#ifdef ALT\n#include \"n2.h\"\n#endif\nlegacy { inline int g() { return 2; } }\n#ifdef ALT\n}\n#endif\n";
    let cases: [(&str, Vec<(&str, &str)>); 3] = [
        (
            "wa-k3-q2-9",
            vec![
                ("b.h", Q2_9_B),
                ("n1.h", n1),
                ("a.cpp", "#include \"b.h\"\n"),
                (
                    "c.cpp",
                    "#define ALT\n#include \"b.h\"\nstatic_assert(other::legacy::g() == 2);\n",
                ),
            ],
        ),
        (
            "wa-k3-q2-9e",
            vec![
                ("b.h", b3),
                ("n2.h", "other { namespace\n"),
                ("a.cpp", "#include \"b.h\"\nint x = legacy::g();\n"),
                ("c.cpp", "#define ALT\n#include \"b.h\"\nint y = other::legacy::g();\n"),
            ],
        ),
        (
            "wa-k3-q2-9f",
            vec![
                ("b.h", Q2_9_B),
                ("n1.h", n1),
                (
                    "a.cpp",
                    "#include \"b.h\"\n#define ALT\n#include \"b.h\"\nstatic_assert(other::legacy::g() == 2);\n",
                ),
            ],
        ),
    ];
    let refused = ["refuse(include_split) b.h:1:1 pin legacy::g()"];
    for (tag, files) in &cases {
        let lp = pin_loop(tag, &rule(), "", files, None);
        assert_refused_then_kept(tag, &lp, &refused, files, None);
    }
}

/// Review K's controls of the class, refused under K2 already, keep refusing:
/// q2-9c (the other namespace's name from a macro of the other unit) and
/// q2-9d (a nested-name definition `namespace other::legacy` in the other
/// reading).
#[test]
fn wa_k3_controls_keep_refusing() {
    let b = "namespace\n#ifdef ALT\nALTX\n#endif\nlegacy { static constexpr int g() { return 2; } }\n#ifdef ALT\n;}\n#endif\n";
    let c = "#define ALT\n#define ALTX other { struct\n#include \"b.h\"\nstatic_assert(other::legacy::g() == 2);\n";
    let b2 = "namespace\n#ifdef ALT\nother::\n#endif\nlegacy { inline int g() { return 2; } }\n";
    let c2 = "namespace other {}\n#define ALT\n#include \"b.h\"\nint y = other::legacy::g();\n";
    let cases: [(&str, Vec<(&str, &str)>); 2] = [
        ("wa-k3-q2-9c", vec![("b.h", b), ("a.cpp", "#include \"b.h\"\n"), ("c.cpp", c)]),
        (
            "wa-k3-q2-9d",
            vec![("b.h", b2), ("a.cpp", "#include \"b.h\"\nint x = legacy::g();\n"), ("c.cpp", c2)],
        ),
    ];
    let refused = ["refuse(include_split) b.h:1:1 pin legacy::g()"];
    for (tag, files) in &cases {
        let lp = pin_loop(tag, &rule(), "", files, None);
        assert_refused_then_kept(tag, &lp, &refused, files, None);
    }
}

/// The plain header every next-level case below includes.
const K3_B: &str = "#pragma once\nnamespace legacy { inline int g() { return 2; } }\n";

/// The name spelled in one reading and made by a macro in another (`#define
/// legacy legacy` before the include): the spelled bit differs, so the lists
/// differ.
#[test]
fn k3_a_name_spelled_in_one_reading_and_macro_made_in_another_refuses() {
    let files = [
        ("b.h", K3_B),
        ("a.cpp", "#include \"b.h\"\nint x = legacy::g();\n"),
        ("c.cpp", "#define legacy legacy\n#include \"b.h\"\nint y = legacy::g();\n"),
    ];
    let lp = pin_loop("k3-spelled", &rule(), "", &files, None);
    let refused = ["refuse(include_split) b.h:2:1 pin legacy::g()"];
    assert_refused_then_kept("k3-spelled", &lp, &refused, &files, None);
}

/// An enclosing inline namespace in one reading: an inline namespace is a path
/// component, so the absolute paths differ (`legacy` against `v1::legacy`).
#[test]
fn k3_an_enclosing_inline_namespace_in_one_reading_refuses() {
    let files = [
        ("b.h", K3_B),
        ("a.cpp", "#include \"b.h\"\nint x = legacy::g();\n"),
        ("c.cpp", "inline namespace v1 {\n#include \"b.h\"\n}\nint y = legacy::g();\n"),
    ];
    let lp = pin_loop("k3-inline-outer", &rule(), "", &files, None);
    let refused = ["refuse(include_split) b.h:2:1 pin legacy::g()"];
    assert_refused_then_kept("k3-inline-outer", &lp, &refused, &files, None);
}

/// A linkage block around the include in one reading: the same entity and
/// path. Blessed to what it does (the members writer writes the block row, so
/// the role rows agree and the header renames); whatever the run writes, `slip
/// verify` accepts the image. (No unit names `legacy::g` after the include: the
/// migration moves blocks and requalifies nothing outside them.)
#[test]
fn k3_a_linkage_block_around_the_include_never_writes_a_wrong_image() {
    let files = [
        ("b.h", K3_B),
        ("a.cpp", "#include \"b.h\"\n"),
        ("c.cpp", "extern \"C++\" {\n#include \"b.h\"\n}\n"),
    ];
    let lp = pin_loop("k3-linkage", &rule(), "", &files, None);
    assert_eq!(lp.end, End::Converged, "{:?}", lp.refusals);
    let blessed: BTreeSet<String> = K3_LINKAGE_BLESSED.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(lp.refusals[0], blessed, "k3-linkage");
    image_compiles("k3-linkage", &lp, None);
    let image = &lp.last.as_ref().unwrap().actual_post;
    let kept = if blessed.is_empty() { "" } else { "kept legacy::g()\n" };
    let (_verify_scratch, verdict) = verify_wa_k1("k3-linkage", &files, image, kept);
    match verdict {
        common::verify_cli_part2::Outcome::Rejected(why) => {
            panic!("k3-linkage: verify rejects: {why}")
        }
        common::verify_cli_part2::Outcome::Skipped(why) => {
            eprintln!("k3-linkage: verify skipped: {why}");
        }
        common::verify_cli_part2::Outcome::Verified => {}
    }
}

/// What [`k3_a_linkage_block_around_the_include_never_writes_a_wrong_image`]
/// refuses in round 1.
const K3_LINKAGE_BLESSED: &[&str] = &[];

/// Design revisit §3.4's tripwires for 193-G2: one written expansion, two
/// copies of the body token. `TWICE(M)` parses `legacy` twice (`::legacy` and
/// `other::legacy`); `N` = `DUP(legacy)` parses one copy as the namespace name
/// and stringizes the other. Both fail closed under K3, and G2 must keep them
/// so: `DUP` refuses `macro_body` (I-b) and cures; `TWICE` stops the fold with
/// `unit_unknown`, since both openings, and so both copies of `g`, sit at the
/// one invocation offset (the members writer declines the shared offset), and
/// nothing is written.
#[test]
fn wa_k2_one_expansion_two_copies_refuses() {
    let twice_m = "#define M namespace legacy { inline int g() { return 1; } }\n#define TWICE(x) x namespace other { x }\n";
    let twice_a = "#include \"m.h\"\nTWICE(M)\nint x = legacy::g() + other::legacy::g();\n";
    let files = [("m.h", twice_m), ("a.cpp", twice_a)];
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with("wa-k2-twice-pre", &pre, None, &[]);
    compiled.unwrap();
    let lp = pin_loop("wa-k2-twice", &rule(), "", &files, None);
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("unit_unknown")),
        "wa-k2-twice: {:?} {:?}",
        lp.end,
        lp.refusals
    );

    let dup_m = "#define DUP(x) namespace x { inline int h() { return 2; } } constexpr char s[] = #x;\n#define N DUP(legacy)\n";
    let dup_a = "#include \"m.h\"\nN\nstatic_assert(sizeof(s) == 7);\nint y = legacy::h();\n";
    let files = [("m.h", dup_m), ("a.cpp", dup_a)];
    let lp = pin_loop("wa-k2-dup", &rule(), "", &files, None);
    assert!(!lp.refusals.is_empty() && !lp.refusals[0].is_empty(), "wa-k2-dup: {:?}", lp.end);
    assert!(
        lp.refusals[0].iter().all(|r| r.starts_with("refuse(macro_body) ")),
        "wa-k2-dup: {:?}",
        lp.refusals
    );
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "wa-k2-dup: {:?}", lp.refusals);
    for (f, text) in files {
        assert_eq!(post(&lp, f), text, "wa-k2-dup: {f}");
    }
    image_compiles("wa-k2-dup", &lp, None);
}

/// The single plain expansion of an owned macro that writes `namespace legacy
/// {` (the shape WP-175 FR9 renamed through the body vote): from K3 it refuses
/// `macro_body` at the invocation pinning its movers, and the pinned run keeps
/// every file. 193-G2 flips this to a rename of `m.h`.
#[test]
fn k3_an_owned_macro_opening_refuses_macro_body_until_token_uses() {
    let files = [
        ("m.h", "#define BEGIN namespace legacy {\n"),
        (
            "a.cpp",
            "#include \"m.h\"\nBEGIN constexpr int g() { return 1; } }\nstatic_assert(legacy::g() == 1);\n",
        ),
    ];
    let lp = pin_loop("k3-owned-macro", &rule(), "", &files, None);
    let refused = ["refuse(macro_body) a.cpp:2:1 pin legacy::g()"];
    assert_refused_then_kept("k3-owned-macro", &lp, &refused, &files, None);
}

/// Review K finding 8 (q2-9b): the body's `{` from an included file in one
/// reading. Pinned as it is: a fold error naming the cause, fail closed.
#[test]
fn k3_a_body_brace_from_an_included_file_fails_closed() {
    let b = "namespace legacy\n#ifdef ALT\n#include \"brace.h\"\n#else\n{\n#endif\ninline int g() { return 2; }\ninline int h() { return 3; }\n}\n";
    let files = [
        ("b.h", b),
        ("brace.h", "{\n"),
        ("a.cpp", "#include \"b.h\"\nint x = legacy::g();\n"),
        ("c.cpp", "#define ALT\n#include \"b.h\"\nint y = legacy::h();\n"),
    ];
    let lp = pin_loop("k3-q2-9b", &rule(), "stay legacy::h()\n", &files, None);
    assert!(matches!(&lp.end, End::FoldError(e) if e.contains("unit_unknown")), "{:?}", lp.end);
}

/// Review K finding 4: an owned header another unit only probes with
/// `__has_include` is lexed by no reading there. Its reading is `probed_only`
/// and does not refuse; the header renames.
#[test]
fn k2_a_has_include_probe_of_an_owned_header_does_not_refuse() {
    let b = "#pragma once\nnamespace legacy { inline int g() { return 2; } }\n";
    let a = "#include \"b.h\"\n";
    let c = "#if __has_include(\"b.h\")\nint y;\n#endif\n";
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
    let lp = pin_loop("k2-has-include", &rule(), "", &files, None);
    assert_converged("k2-has-include", &lp, None);
    assert_eq!(lp.rounds, 1, "{:?}", lp.refusals);
    assert_eq!(post(&lp, "b.h"), b.replace("namespace legacy", "namespace acme"));
    assert_eq!(post(&lp, "a.cpp"), a);
    assert_eq!(post(&lp, "c.cpp"), c);
}

/// `slip verify` rejects the image the run would write for each WA-K2 shape
/// (`m.h`'s body token renamed, every other file as it was), with and without
/// the shape's assertions where it has one.
#[test]
fn wa_k2_verify_rejects_the_naive_images() {
    for (tag, files) in wa_k2_cases() {
        let naive: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|(p, t)| {
                let t = if *p == "m.h" {
                    t.replace("legacy {", "acme {").replace("NS legacy", "NS acme")
                } else {
                    (*t).to_owned()
                };
                ((*p).to_owned(), t.into_bytes())
            })
            .collect();
        assert_ne!(
            naive["m.h"],
            files.iter().find(|(p, _)| *p == "m.h").unwrap().1.as_bytes(),
            "{tag}"
        );
        let (_verify_scratch, verdict) = verify_wa_k1(&format!("{tag}-naive"), &files, &naive, "");
        match verdict {
            common::verify_cli_part2::Outcome::Rejected(_) => {}
            common::verify_cli_part2::Outcome::Skipped(why) => {
                eprintln!("{tag}: verify skipped: {why}");
            }
            common::verify_cli_part2::Outcome::Verified => {
                panic!("{tag}: verify accepts the naive WA-K2 image")
            }
        }
    }
}

/// Review K finding 6 (WP-223): relocating into an owned namespace that already
/// exists verifies cleanly once `verify_cli` passes `--owned` to `slip parse`
/// and `enumerate` to `slip declare` (flipped from WP-193's K3 pin).
#[test]
fn verify_into_an_owned_existing_destination() {
    let pre = "namespace acme { inline int d() { return 3; } }\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::d(); }\n";
    let post = "namespace acme { inline int d() { return 3; } }\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::d(); }\n";
    let files = [("a.cpp", pre)];
    let image = BTreeMap::from([("a.cpp".to_owned(), post.as_bytes().to_vec())]);
    assert_verified(
        "k3-f6-owned-destination",
        verify_wa_k1("k3-f6-owned-destination", &files, &image, ""),
    );
}

/// I-b at the map (design revisit §4): with the basis's refusal removed (a
/// patched basis, so the fold's own `macro_body` does not hide it), the tier-2
/// arm of `plan_blocks` still refuses `macro_body` at the invocation pinning the
/// local movers, and writes no `replace` in the owned macro body. Kills "the
/// tier-2 arm votes `replace` again".
#[test]
fn k3_the_map_refuses_an_owned_macro_body_name_without_a_basis_refusal() {
    let files = [
        ("m.h", "#define BEGIN namespace legacy {\n"),
        ("a.cpp", "#include \"m.h\"\nBEGIN constexpr int g() { return 1; } }\n"),
    ];
    let (_plan_scratch, _plan_tree, plan) =
        plan_observer("k3-map-tier2", &files, "a.cpp", |part| {
            for b in &mut part.blocks {
                b.refusals.clear();
            }
        });
    let plan = plan.unwrap();
    let pins = plan.pins.unwrap_or_default();
    assert!(
        pins.iter().any(|e| e.reasons.contains(&Reason::MacroBody) && !e.pins.is_empty()),
        "{pins:?}"
    );
    let m_h = plan.edits.files.iter().position(|f| f.path.ends_with(b"/m.h"));
    assert!(
        plan.edits.claims.iter().all(|c| Some(c.file as usize) != m_h),
        "no claim in m.h: {:?}",
        plan.edits.claims
    );
}

/// The class of WA-K3, "a cross-reading agreement check that compares less than
/// the role the edit assumes": the implementer's variants beyond the design's
/// list. In each, `c.cpp` reads `b.h`'s opening in another role than `a.cpp`
/// does; the pre-image compiles, the rename with no refusal does not (or, for
/// `detail`, is sound and refused by design: the component count is in the
/// role), and the run refuses `include_split` at the opening, then keeps.
#[test]
fn k3_class_variants_refuse() {
    let plain = "#pragma once\nnamespace legacy { inline int g() { return 2; } }\n";
    let twice = "namespace legacy { inline int g() { return 2; } }\n";
    let sub = "#pragma once\nnamespace legacy\n#ifdef SUB\n::detail\n#endif\n{ inline int g() { return 2; } }\n";
    let cases: [(&str, &str, &str, &str, &str, bool); 5] = [
        (
            "k3v-enclosing-named",
            plain,
            "#include \"b.h\"\n",
            "namespace outer {\n#include \"b.h\"\n}\nint y = outer::legacy::g();\n",
            "refuse(include_split) b.h:2:1 pin legacy::g()",
            true,
        ),
        (
            "k3v-define-to-other",
            plain,
            "#include \"b.h\"\n",
            "#define legacy other\n#include \"b.h\"\nint y = other::g();\n",
            "refuse(include_split) b.h:2:1 pin legacy::g()",
            true,
        ),
        (
            "k3v-unnamed-enclosing",
            plain,
            "#include \"b.h\"\n",
            "namespace {\n#include \"b.h\"\n}\nint y = legacy::g();\n",
            "refuse(include_split) b.h:2:1 pin legacy::g()",
            true,
        ),
        (
            "k3v-twice-in-one-unit",
            twice,
            "#include \"b.h\"\n",
            "namespace other {\n#include \"b.h\"\n}\n#include \"b.h\"\nint y = other::legacy::g() + legacy::g();\n",
            "refuse(include_split) b.h:1:1 pin legacy::g()",
            true,
        ),
        (
            "k3v-detail-component",
            sub,
            "#include \"b.h\"\n",
            "#define SUB\n#include \"b.h\"\n",
            "refuse(include_split) b.h:2:1 pin legacy::detail::g(), legacy::g()",
            false,
        ),
    ];
    for (tag, b, a, c, refused, naive_fails) in cases {
        let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
        let pre: BTreeMap<String, Vec<u8>> =
            files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
        let (_compile_scratch, _compile_tree, compiled) =
            compile_with(&format!("{tag}-pre"), &pre, None, &[]);
        compiled.unwrap();
        let mut naive = pre.clone();
        naive
            .insert("b.h".to_owned(), b.replace("namespace legacy", "namespace acme").into_bytes());
        let (_naive_res_scratch, _naive_res_tree, naive_res) =
            compile_with(&format!("{tag}-naive"), &naive, None, &[]);
        assert_eq!(
            naive_res.is_err(),
            naive_fails,
            "{tag}: the rename with no refusal: {naive_res:?}"
        );
        let lp = pin_loop(tag, &rule(), "", &files, None);
        assert_refused_then_kept(tag, &lp, &[refused], &files, None);
    }
}

// ---------------------------------------------------------------------------
// WP-193 closing round: re-check l's findings as tests
// (`.build/review-193/l/findings.md` in the coordinator's workspace; probes in
// its `zz_review193l.rs`).

/// `p.h` of re-check l's Q3 probes: a declared-only primary beside a class that
/// moves, so its root block is `Mixed` once the primary stays.
const L7_P_MIXED: &str = "#pragma once\nnamespace legacy { namespace yaml {\ntemplate <class T> struct SequenceElementTraits;\nstruct Hex8 { unsigned char v; };\n} }\n";
/// The same primary, defined and alone in its block.
const L7_P_ALONE: &str = "#pragma once\nnamespace legacy { namespace yaml {\ntemplate <class T> struct SequenceElementTraits {};\n} }\n";
/// An owned macro that writes the root, the nested opening and an explicit
/// specialisation at one offset (LLVM's `LLVM_YAML_IS_SEQUENCE_VECTOR` shape).
const L7_M: &str = "#pragma once\n#include \"p.h\"\n#define IS_SEQ(TYPE) namespace legacy { namespace yaml { template <> struct SequenceElementTraits<TYPE> { static const bool flow = true; }; } }\n";

/// Re-check l finding 1 (P1, `l7-d3`), carried to WP-194 (`docs/wp/WP-194.md`
/// "Carried from WP-193's closing round"). Round 1 refuses the macro-written
/// block and pins its specialisation; the primary stays with it (`S7Primary`),
/// but it sits in a `Mixed` block of `p.h`. Before WP-252 that block was renamed
/// whole (N-D2), so the primary moved to `acme` and the image did not compile
/// (clang: no template named `SequenceElementTraits`). WP-252 H-F: round 2 refuses
/// `stay_not_honoured` at `p.h`'s root pinning `Hex8`, and round 3 keeps every
/// file; the image compiles and `slip verify` accepts it.
#[test]
fn carried_to_wp_194_l7_d3_a_mixed_primary_moves_away_from_its_pinned_macro_specialisation() {
    let a = "#include \"m.h\"\nIS_SEQ(int)\n";
    let files = [("p.h", L7_P_MIXED), ("m.h", L7_M), ("a.cpp", a)];
    let lp = pin_loop("l7-d3", &rule(), "", &files, None);
    let pin = "legacy::yaml::SequenceElementTraits<int>";
    // WP-249: the macro-written specialisation's name refuses, pinning (§11.9
    // (3)) every mover declaring the name it looks up: the primary as well as
    // the specialisation. Since WP-373 that name is tier-2 text, refused where
    // it is written (`m.h`, a declaring landing); the invocation keeps the
    // specialisation's own refusals.
    let r1 = BTreeSet::from([
        format!("refuse(include_split) a.cpp:2:1 pin {pin}"),
        format!("refuse(macro_body) a.cpp:2:1 pin {pin}"),
        format!("refuse(macro_body) m.h:3:77 pin {pin}, legacy::yaml::SequenceElementTraits"),
    ]);
    let r2 =
        BTreeSet::from(["refuse(stay_not_honoured) p.h:2:1 pin legacy::yaml::Hex8".to_owned()]);
    assert_eq!(
        (&lp.end, lp.rounds, &lp.refusals[0], &lp.refusals[1]),
        (&End::Converged, 3, &r1, &r2),
        "{:?}",
        lp.refusals
    );
    assert_eq!(
        lp.policy,
        format!("stay legacy::yaml::SequenceElementTraits\nstay {pin}\nstay legacy::yaml::Hex8\n")
    );
    assert_eq!(post(&lp, "p.h"), L7_P_MIXED);
    assert_eq!(post(&lp, "m.h"), L7_M);
    assert_eq!(post(&lp, "a.cpp"), a);
    let image = &lp.last.as_ref().unwrap().actual_post;
    let (_compile_scratch, _compile_tree, compiled) = compile("l7-d3", image, None);
    compiled.unwrap();
}

/// Re-check l's Q3 control (`zz_m_q3_primary_follows_pinned_macro_spec`, `d2`):
/// a primary alone in its block stays with its pinned macro-written
/// specialisation (`S7Primary`, from Kiln's `spec_info`), so nothing is edited:
/// with the stay given up front, and through the pin loop from no policy.
#[test]
fn k3_a_primary_alone_in_its_block_stays_with_its_pinned_macro_specialisation() {
    let a = "#include \"m.h\"\nIS_SEQ(int)\n";
    let files = [("p.h", L7_P_ALONE), ("m.h", L7_M), ("a.cpp", a)];
    let pin = "legacy::yaml::SequenceElementTraits<int>";
    let res = run_inline_case(
        "l7-d2-pinned",
        rule(),
        &format!("stay {pin}\n"),
        &files,
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let lp = pin_loop("l7-d2", &rule(), "", &files, None);
    // WP-249: the primary is pinned too (§11.9 (3), see `l7-d3`), by the
    // tier-2 refusal of the name in `m.h` (WP-373).
    let refused = [
        format!("refuse(include_split) a.cpp:2:1 pin {pin}"),
        format!("refuse(macro_body) a.cpp:2:1 pin {pin}"),
        format!("refuse(macro_body) m.h:3:77 pin {pin}, legacy::yaml::SequenceElementTraits"),
    ];
    let refused: Vec<&str> = refused.iter().map(String::as_str).collect();
    assert_refused_then_kept("l7-d2", &lp, &refused, &files, None);
}

/// `p.h` of re-check l's explicit instantiation probes.
const L3_PRIMARY: &str = "#pragma once\nnamespace legacy { namespace yaml {\ntemplate <class T> struct Tr { static constexpr int v = 0; };\n} }\n";

/// Re-check l finding 2 (P1, `l3-explicit-instantiation`), carried to WP-195
/// (`docs/wp/WP-195.md` "Carried from WP-193's closing round"): an explicit
/// instantiation at namespace scope names the primary through `legacy::`. Before
/// WP-249 the qualifier was not requalified (R3), the image did not compile and
/// `slip verify` rejected it (`not_parsed`). WP-249's writer requalifies it
/// (rung 1): the image compiles and `slip verify` accepts it.
#[test]
fn wp249_l3_an_explicit_instantiation_s_qualifier_is_requalified() {
    let a = "#include \"p.h\"\ntemplate struct legacy::yaml::Tr<char>;\n";
    let files = [("p.h", L3_PRIMARY), ("a.cpp", a)];
    let lp = pin_loop("l3-explicit-instantiation", &rule(), "", &files, None);
    assert_eq!((&lp.end, lp.rounds, &lp.refusals[0]), (&End::Converged, 1, &BTreeSet::new()));
    assert_eq!(post(&lp, "p.h"), L3_PRIMARY.replace("namespace legacy {", "namespace acme {"));
    assert_eq!(post(&lp, "a.cpp"), a.replace("legacy::yaml", "acme::yaml"));
    let image = &lp.last.as_ref().unwrap().actual_post;
    let (_compile_scratch, _compile_tree, compiled) =
        compile("l3-explicit-instantiation", image, None);
    compiled.unwrap();
    let (_verify_scratch, verdict) = verify_wa_k1("l3-explicit-instantiation", &files, image, "");
    match verdict {
        common::verify_cli_part2::Outcome::Rejected(why) => panic!("l3: verify rejects: {why}"),
        common::verify_cli_part2::Outcome::Skipped(why) => eprintln!("l3: verify skipped: {why}"),
        common::verify_cli_part2::Outcome::Verified => {}
    }
}

/// Re-check l finding 3 (P3, `l5-has-embed-only`): an owned header another
/// unit only probes with `__has_embed` over-refuses `include_split` at
/// `b.h:1:1` and converges with nothing edited. Kiln fills `Query.file` for
/// `__has_include` only, so the probing unit has an owned input with no
/// instance and no query row naming it, and its reading is opaque.
///
/// Kiln request (sent by the coordinator): fill `Query.file` for `__has_embed`
/// as for `__has_include` (KN2's territory). Then this probe is `probed_only`
/// and the run renames `b.h` in one round, as
/// `k2_a_has_include_probe_of_an_owned_header_does_not_refuse` does.
#[test]
fn k2_a_has_embed_probe_of_an_owned_header_refuses_until_kiln_names_its_file() {
    let b = "namespace legacy { inline int g() { return 2; } }\n";
    let a = "#include \"b.h\"\nint x = legacy::g();\n";
    let c = "#if __has_embed(\"b.h\")\nint y;\n#endif\n";
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
    let lp = pin_loop("l5-has-embed-only", &rule(), "", &files, None);
    let refused = ["refuse(include_split) b.h:1:1 pin legacy::g()"];
    assert_refused_then_kept("l5-has-embed-only", &lp, &refused, &files, None);
}

/// Re-check l finding 4 (`m-both`): one owned macro writes the root and the
/// nested `yaml` opening at one offset. The nested opening's role row is
/// incomplete (`whole_macro_nested`), so the block refuses `include_split`, and
/// its unspelled root refuses `macro_body`; both are asserted (finding 5 notes
/// the double refusal: the pins are the same). With the pin the run keeps every
/// file. Kills mutant R2 (the nested row written complete): the blob is then
/// malformed, a complete role row with no block row (`BadBlob`).
#[test]
fn k3_one_macro_writing_the_root_and_a_nested_opening_refuses_both() {
    let m = "#pragma once\n#define BOTH(T) namespace legacy { namespace yaml { template <> struct Tr<T> {}; } }\nnamespace legacy { namespace yaml { template <class T> struct Tr; } }\n";
    let files = [("m.h", m), ("a.cpp", "#include \"m.h\"\nBOTH(int)\n")];
    let lp = pin_loop("m-both", &rule(), "", &files, None);
    let refused = [
        // WP-249: the primary is pinned too (§11.9 (3), see `l7-d3`), by the
        // tier-2 refusal of the name in `m.h` (WP-373).
        "refuse(include_split) a.cpp:2:1 pin legacy::yaml::Tr<int>",
        "refuse(macro_body) a.cpp:2:1 pin legacy::yaml::Tr<int>",
        "refuse(macro_body) m.h:2:72 pin legacy::yaml::Tr<int>, legacy::yaml::Tr",
    ];
    assert_refused_then_kept("m-both", &lp, &refused, &files, None);
}

/// Re-check l finding 5 (mutant R3): the name of a definition whose two ends
/// lie in one inclusion of `b.h` comes from another inclusion of the same file
/// (`b.h` includes itself between the keyword and the brace). `spans_inclusions`
/// does not decline it (its two ends are in one inclusion); `same_inclusion`
/// does (`name_elsewhere`), so no opening holds `g` and the extract fails
/// closed (`unit_unknown`, the q2-9b class). Kills R3 (drop `same_inclusion`),
/// under which the opening is recorded with the name token of the inner
/// inclusion and `b.h`'s `legacy` at line 7 is renamed in one round.
#[test]
fn k3_a_name_from_another_inclusion_of_the_same_file_fails_closed() {
    let b = "#ifndef B_ONCE\n#define B_ONCE\nnamespace\n#include \"b.h\"\n{ inline int g() { return 2; } }\n#else\nlegacy\n#endif\n";
    let files = [("b.h", b), ("a.cpp", "#include \"b.h\"\nint x = legacy::g();\n")];
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with("r3-self-include-pre", &pre, None, &[]);
    compiled.unwrap();
    let lp = pin_loop("r3-self-include", &rule(), "", &files, None);
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("unit_unknown") && e.contains("legacy::g()")),
        "{:?}",
        lp.end
    );
    assert_eq!(lp.rounds, 1);
}

/// Re-check l's Q1 variants v2 and v3 (finding 5, N): the keyword or the name
/// token of a header's opening comes from another file in one reading. These
/// fail closed: a fold error naming the unit (`unit_unknown`, the q2-9b class:
/// no pin cures it), or an `include_split` refusal that converges with nothing
/// edited. Pinned as they are.
#[test]
fn k3_a_keyword_or_name_from_another_file_fails_closed() {
    let unit_unknown = |tag: &str, files: &[(&str, &str)], obs: Obs<'_>| {
        let lp = pin_loop(tag, &rule(), "", files, obs);
        assert!(
            matches!(&lp.end, End::FoldError(e) if e.contains("unit_unknown") && e.contains("legacy::g()")),
            "{tag}: {:?}",
            lp.end
        );
        assert_eq!(lp.rounds, 1, "{tag}");
    };
    let a = "#include \"b.h\"\nint x = legacy::g();\n";
    let c = "#define KW\n#include \"b.h\"\nint y = legacy::g();\n";
    // v2: the keyword from an owned header in one reading.
    let b = "#ifdef KW\n#include \"kw.h\"\n#else\nnamespace\n#endif\nlegacy { inline int g() { return 2; } }\n";
    unit_unknown(
        "l1-v2-kw-owned",
        &[("b.h", b), ("kw.h", "namespace\n"), ("a.cpp", a), ("c.cpp", c)],
        None,
    );
    // v2b: ... from a read-only dependency.
    let b = "#ifdef KW\n#include <kw.h>\n#else\nnamespace\n#endif\nlegacy { inline int g() { return 2; } }\n";
    unit_unknown(
        "l1-v2b-kw-dep",
        &[("b.h", b), ("dep/kw.h", "namespace\n"), ("a.cpp", a), ("c.cpp", c)],
        None,
    );
    // v2c: the other reading opens `other` and a class from the other file.
    let b = "#ifdef KW\n#include \"kw2.h\"\n#else\nnamespace\n#endif\nlegacy { static constexpr int g() { return 2; } }\n#ifdef KW\n;}\n#endif\n";
    let c2 = "#define KW\n#include \"b.h\"\nstatic_assert(other::legacy::g() == 2);\n";
    let files = [("b.h", b), ("kw2.h", "namespace other { struct\n"), ("a.cpp", a), ("c.cpp", c2)];
    let lp = pin_loop("l1-v2c-kw-other", &rule(), "", &files, None);
    assert_refused_then_kept(
        "l1-v2c-kw-other",
        &lp,
        &["refuse(include_split) b.h:4:1 pin legacy::g()"],
        &files,
        None,
    );
    // v3: the name token from a header in one reading, from the main file in the other.
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DH"]), ("a.cpp", &[])];
    let a3 = "namespace\n#ifdef H\n#include \"n.h\"\n#else\nlegacy\n#endif\n{ inline int g() { return 2; } }\nint x = legacy::g();\n";
    unit_unknown("l1-v3-name-in-header", &[("a.cpp", a3), ("n.h", "legacy\n")], Some(obs));
    // v3b: the header names another namespace.
    let a3b = "namespace\n#ifdef H\n#include \"n.h\"\n#else\nlegacy\n#endif\n{ inline int g() { return 2; } }\n#ifdef H\nint x = other::g();\n#else\nint x = legacy::g();\n#endif\n";
    let files = [("a.cpp", a3b), ("n.h", "other\n")];
    let lp = pin_loop("l1-v3b-other-name-in-header", &rule(), "", &files, Some(obs));
    assert_refused_then_kept(
        "l1-v3b",
        &lp,
        &["refuse(include_split) a.cpp:1:1 pin legacy::g()"],
        &files,
        Some(obs),
    );
    // v3c: the header's keyword, the main file's name.
    let k = "#pragma once\nnamespace\n";
    let c3 = "#include \"k.h\"\nlegacy { inline int g() { return 2; } }\nint y = legacy::g();\n";
    let a3c = "namespace legacy { inline int h() { return 3; } }\nint x = legacy::h();\n";
    unit_unknown(
        "l1-v3c-keyword-header-name-main",
        &[("k.h", k), ("c.cpp", c3), ("a.cpp", a3c)],
        None,
    );
}

/// `slip verify` on `post` against `files` under rule `r` (every `.cpp` file an
/// observer, no `kept` line).
fn verify_rule(
    tag: &str,
    r: &MigrateRule,
    files: &[(&str, &str)],
    post: &BTreeMap<String, Vec<u8>>,
) -> (case_scratch::Scratch, common::verify_cli_part2::Outcome) {
    let pre: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    let root =
        case_scratch::Scratch::from_root(common::work_root, &format!("{tag}-verify")).unwrap();
    let pre_dir = write_tree(&root, "pre", &pre);
    let post_dir = write_tree(&root, "post", post);
    let obs = cpp_observers(files);
    let name = |p: &[Vec<u8>]| MigrateRule::format_path(p);
    let declared = format!(
        "relocate {} => {} :: {}\n",
        name(&r.from),
        name(&r.to[..r.to.len() - 1]),
        String::from_utf8_lossy(&r.to[r.to.len() - 1])
    );
    let img = common::verify_cli_part2::Image {
        pre: &pre_dir,
        post: &post_dir,
        observers: &obs,
        declared: &declared,
        kept_keys: &[],
        std: "c++20",
    };
    let outcome = common::verify_cli_part2::verify_image(&root.join("work"), &img);
    (root, outcome)
}

/// `files` with `edits` (`(file, text)`) applied: a hand-written image.
fn image_of(files: &[(&str, &str)], edits: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    let mut m: BTreeMap<String, Vec<u8>> =
        files.iter().map(|(p, t)| ((*p).to_owned(), t.as_bytes().to_vec())).collect();
    for (p, t) in edits {
        m.insert((*p).to_owned(), t.as_bytes().to_vec());
    }
    m
}

fn assert_rejected(
    tag: &str,
    (_scratch, o): (case_scratch::Scratch, common::verify_cli_part2::Outcome),
) {
    match o {
        common::verify_cli_part2::Outcome::Rejected(_) => {}
        common::verify_cli_part2::Outcome::Skipped(why) => {
            eprintln!("{tag}: verify skipped: {why}");
        }
        common::verify_cli_part2::Outcome::Verified => {
            panic!("{tag}: verify accepts the wrong image")
        }
    }
}

fn assert_verified(
    tag: &str,
    (_scratch, o): (case_scratch::Scratch, common::verify_cli_part2::Outcome),
) {
    match o {
        common::verify_cli_part2::Outcome::Verified => {}
        common::verify_cli_part2::Outcome::Skipped(why) => {
            eprintln!("{tag}: verify skipped: {why}");
        }
        common::verify_cli_part2::Outcome::Rejected(why) => panic!("{tag}: verify rejects: {why}"),
    }
}

/// The loop renamed in one round with no refusal and `slip verify` accepts the
/// image (a control of re-check l's Q1 variants).
fn assert_renamed_and_verified(tag: &str, r: &MigrateRule, files: &[(&str, &str)], obs: Obs<'_>) {
    let lp = pin_loop(tag, r, "", files, obs);
    assert_eq!(
        (&lp.end, lp.rounds, &lp.refusals[0]),
        (&End::Converged, 1, &BTreeSet::new()),
        "{tag}"
    );
    let image = &lp.last.as_ref().unwrap().actual_post;
    assert!(
        files.iter().any(|(p, t)| image.get(*p).is_some_and(|v| v != t.as_bytes())),
        "{tag}: nothing renamed"
    );
    image_compiles(tag, &lp, obs);
    assert_verified(tag, verify_rule(tag, r, files, image));
}

/// Re-check l's Q1 v1 (CWG2061): `namespace legacy {` after `inline namespace v1
/// { namespace legacy {} }` reopens `v1::legacy`, so the two observers' role
/// lists at `b.h:1:1` are equal in offset, name and component and differ in
/// path. The block refuses and converges with nothing edited; the naive rename
/// compiles and `slip verify` rejects it. With one observer the rename is right.
#[test]
fn k3_q1_v1_cwg2061_a_reopening_through_the_inline_set_refuses() {
    let b = "namespace legacy { inline int g() { return 2; } }\n";
    let a = "#include \"b.h\"\nint x = legacy::g();\n";
    let c = "inline namespace v1 { namespace legacy { inline int h() { return 1; } } }\n#include \"b.h\"\nint y = v1::legacy::g() + legacy::h();\n";
    let c2 = "inline namespace v1 { namespace legacy { inline int h() { return 1; } } }\n#include \"b.h\"\nint y = legacy::g() + legacy::h();\n";
    let refused = ["refuse(include_split) b.h:1:1 pin legacy::g()"];
    for (tag, cc) in [("l1-v1-cwg2061", c), ("l1-v1b-cwg2061-plain", c2)] {
        let files = [("b.h", b), ("a.cpp", a), ("c.cpp", cc)];
        let lp = pin_loop(tag, &rule(), "", &files, None);
        assert_refused_then_kept(tag, &lp, &refused, &files, None);
    }
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c2)];
    let naive = image_of(
        &files,
        &[
            ("b.h", "namespace acme { inline int g() { return 2; } }\n"),
            ("a.cpp", "#include \"b.h\"\nint x = acme::g();\n"),
            (
                "c.cpp",
                "inline namespace v1 { namespace legacy { inline int h() { return 1; } } }\n#include \"b.h\"\nint y = acme::g() + legacy::h();\n",
            ),
        ],
    );
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with("l1-v1b-naive", &naive, None, &[]);
    compiled.unwrap();
    assert_rejected("l1-v1b-naive", verify_rule("l1-v1b-naive", &rule(), &files, &naive));
    // One observer: `b.h` reopens `v1::legacy`, which is not `--from`, so
    // nothing is edited and nothing refuses.
    let files = [("b.h", b), ("c.cpp", c2)];
    let lp = pin_loop("l1-v1c-cwg2061-one-obs", &rule(), "", &files, None);
    assert_eq!((&lp.end, lp.rounds, &lp.refusals[0]), (&End::Converged, 1, &BTreeSet::new()));
    for (f, text) in files {
        assert_eq!(post(&lp, f), text, "l1-v1c: {f}");
    }
    image_compiles("l1-v1c", &lp, None);
}

/// Re-check l's Q1 v4: `namespace legacy::inner {` in one reading against
/// `namespace legacy { namespace inner {` in the other (equal offsets, other
/// components), and `legacy::inner` against `other::inner`: each refuses at
/// `b.h:1:1` and converges. The nested-name control renames and verifies.
#[test]
fn k3_q1_v4_a_nested_name_against_nested_openings_refuses() {
    let b = "namespace legacy\n#ifdef N\n::inner\n#else\n{ namespace inner\n#endif\n{ inline int g() { return 2; } }\n#ifndef N\n}\n#endif\n";
    let a = "#include \"b.h\"\nint x = legacy::inner::g();\n";
    let c = "#define N\n#include \"b.h\"\nint y = legacy::inner::g();\n";
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
    let refused = ["refuse(include_split) b.h:1:1 pin legacy::inner::g()"];
    let lp = pin_loop("l1-v4-root", &rule(), "", &files, None);
    assert_refused_then_kept("l1-v4-root", &lp, &refused, &files, None);
    let inner = rr("legacy::inner", "legacy::acme");
    let lp = pin_loop("l1-v4b-inner", &inner, "", &files, None);
    assert_refused_then_kept("l1-v4b-inner", &lp, &refused, &files, None);
    let b3 = "namespace\n#ifdef N\nother\n#else\nlegacy\n#endif\n::inner { inline int g() { return 2; } }\n";
    let a3 = "namespace legacy {}\n#include \"b.h\"\nint x = legacy::inner::g();\n";
    let c3 = "namespace other {}\n#define N\n#include \"b.h\"\nint y = other::inner::g();\n";
    let files = [("b.h", b3), ("a.cpp", a3), ("c.cpp", c3)];
    let lp = pin_loop("l1-v4d-first-component-differs", &inner, "", &files, None);
    assert_refused_then_kept("l1-v4d", &lp, &refused, &files, None);
    // Control: nested-name in both readings.
    let b5 = "namespace legacy::inner { inline int g() { return 2; } }\n";
    let files =
        [("b.h", b5), ("a.cpp", "#include \"b.h\"\n"), ("c.cpp", "#define N\n#include \"b.h\"\n")];
    assert_renamed_and_verified("l1-v4c-control", &inner, &files, None);
}

/// Re-check l's Q1 v5: `inline` written by a macro in one reading only. The
/// readings disagree on the entity's inline flag: `include_split`, and
/// `inline_mismatch` where an opening of the inline root is written plain in a
/// reading, then convergence with nothing edited.
#[test]
fn k3_q1_v5_a_macro_written_inline_in_one_reading_refuses() {
    // (tag, files, refusals of round 1)
    // WP-249 FR1: and the R4 `inline_view` sites of `g()` through the inline root,
    // each with its round-1 pin ([`assert_r4_loop`]).
    type Case<'a> =
        (&'a str, Vec<(&'a str, &'a str)>, &'a [&'a str], &'a [(&'a str, Option<&'a str>)]);
    let b = "OPEN legacy { inline int g() { return 2; } }\n";
    let a = "#define OPEN inline namespace\n#include \"b.h\"\nint x = g();\n";
    let c = "#define OPEN namespace\n#include \"b.h\"\nint y = legacy::g();\n";
    let c2 = "inline namespace legacy {}\n#define OPEN namespace\n#include \"b.h\"\nint y = g();\n";
    let b3 = "INL namespace legacy { inline int g() { return 2; } }\n";
    let a3 = "#define INL inline\n#include \"b.h\"\nint x = g();\n";
    let c3 = "inline namespace legacy {}\n#define INL\n#include \"b.h\"\nint y = g();\n";
    let c4 = "#include <pre.h>\n#define INL\n#include \"b.h\"\nint y = g();\n";
    let split = "refuse(include_split) b.h:1:1 pin legacy::g()";
    let inl3 = [
        split,
        "refuse(include_split) b.h:1:5 pin legacy::g()",
        "refuse(inline_mismatch) b.h:1:5 pin legacy::g()",
    ];
    let g = Some("legacy::g()");
    let both = [("a.cpp:3:9", g), ("c.cpp:4:9", g)];
    let cases: [Case<'_>; 4] = [
        (
            "l1-v5-open-macro",
            vec![("b.h", b), ("a.cpp", a), ("c.cpp", c)],
            &[split],
            &[("a.cpp:3:9", g)],
        ),
        (
            "l1-v5b-open-macro-inline-elsewhere",
            vec![("b.h", b), ("a.cpp", a), ("c.cpp", c2)],
            &["refuse(inline_mismatch) b.h:1:1 pin legacy::g()"],
            // `a.cpp`'s refuses from round 2, once `g` stays.
            &[("a.cpp:3:9", None), ("c.cpp:4:9", g)],
        ),
        (
            "l1-v5c-inl-inline-elsewhere",
            vec![("b.h", b3), ("a.cpp", a3), ("c.cpp", c3)],
            &inl3,
            &both,
        ),
        (
            "l1-v5d-inline-in-dep",
            vec![
                ("b.h", b3),
                ("dep/pre.h", "inline namespace legacy {}\n"),
                ("a.cpp", a3),
                ("c.cpp", c4),
            ],
            &inl3,
            &both,
        ),
    ];
    for (tag, files, refused, r4) in cases {
        let lp = pin_loop(tag, &rule(), "", &files, None);
        // The pre-images reopen an inline namespace non-inline (a warning).
        assert_r4_loop(tag, &lp, refused, r4);
        for (f, text) in &files {
            if !f.starts_with("dep/") {
                assert_eq!(post(&lp, f), *text, "{tag}: {f}");
            }
        }
        let (_compile_scratch, _compile_tree, compiled) =
            compile_with(tag, &lp.last.as_ref().unwrap().actual_post, None, &["-Idep"]);
        compiled.unwrap();
    }
}

/// Re-check l's Q1 v7: one header reached by two paths (a symbolic link to a
/// directory, `..`). The paths resolve to one file, whose readings disagree
/// (class in one, namespace in the other): `include_split` at `b.h:4:1`,
/// convergence with nothing edited, in two observers, in one, and through a
/// read-only dependency's link. The control (the link in one unit, the plain
/// path in the other, one reading) renames and verifies.
#[test]
fn k3_q1_v7_one_header_reached_by_two_paths_refuses() {
    let b = "#ifdef AS_CLASS\nstruct\n#else\nnamespace\n#endif\nlegacy { static constexpr int g() { return 2; } }\n";
    let refused = ["refuse(include_split) b.h:4:1 pin legacy::g()"];
    let a =
        format!("struct Outer {{\n#define AS_CLASS\n#include \"inc/b.h\"\n;\n}};\n{WA_K1_TRAIT}");
    let c = "#include \"b.h\"\nint y = legacy::g();\n";
    let files = [("b.h", b), ("inc/@@dirlink", "."), ("a.cpp", a.as_str()), ("c.cpp", c)];
    let lp = pin_loop("l1-v7-symlink-two-obs", &rule(), "", &files, None);
    assert_refused_then_kept("l1-v7", &lp, &refused, &files, None);
    let a3 = format!(
        "struct Outer {{\n#define AS_CLASS\n#include \"inc/b.h\"\n;\n}};\n#undef AS_CLASS\n#include \"b.h\"\n{WA_K1_TRAIT}"
    );
    let files = [("b.h", b), ("inc/@@dirlink", "."), ("a.cpp", a3.as_str())];
    let lp = pin_loop("l1-v7c-symlink-one-tu", &rule(), "", &files, None);
    assert_refused_then_kept("l1-v7c", &lp, &refused, &files, None);
    let a4 = format!("struct Outer {{\n#define AS_CLASS\n#include <b.h>\n;\n}};\n{WA_K1_TRAIT}");
    let files = [("b.h", b), ("dep/@@dirlink", ".."), ("a.cpp", a4.as_str()), ("c.cpp", c)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-Idep"]), ("c.cpp", &[])];
    let lp = pin_loop("l1-v7d-dep-link", &rule(), "", &files, Some(obs));
    assert_refused_then_kept("l1-v7d", &lp, &refused, &files, Some(obs));
    // Control.
    let b2 = "namespace legacy { inline int g() { return 2; } }\n";
    let files = [
        ("b.h", b2),
        ("inc/@@dirlink", "."),
        ("a.cpp", "#include \"inc/b.h\"\n"),
        ("c.cpp", "#include \"b.h\"\n"),
    ];
    assert_renamed_and_verified("l1-v7b-symlink-control", &rule(), &files, None);
}

/// Re-check l's Q1 v9 (N2's case end to end): the readings differ only in the
/// role's path. One wraps the block in a same-file `namespace legacy {` (so
/// `in_included_root` is false in both). Refuses at `b.h:2:1` pinning both
/// units, in two observers and in two readings of one unit, and converges with
/// nothing edited; the naive rename compiles and `slip verify` rejects it.
#[test]
fn k3_q1_v9_only_the_path_differs_refuses() {
    let b = "#ifdef W\nnamespace legacy {\n#endif\nnamespace legacy { inline int g() { return 2; } }\n#ifdef W\n}\n#endif\n";
    let refused = ["refuse(include_split) b.h:2:1 pin legacy::g(), legacy::legacy::g()"];
    let a = "#include \"b.h\"\nint x = legacy::g();\n";
    let c = "#define W\n#include \"b.h\"\nint y = legacy::legacy::g();\n";
    let files = [("b.h", b), ("a.cpp", a), ("c.cpp", c)];
    let lp = pin_loop("l1-v9-only-path", &rule(), "", &files, None);
    assert_refused_then_kept("l1-v9", &lp, &refused, &files, None);
    let naive = image_of(
        &files,
        &[
            (
                "b.h",
                "#ifdef W\nnamespace acme {\n#endif\nnamespace acme { inline int g() { return 2; } }\n#ifdef W\n}\n#endif\n",
            ),
            ("a.cpp", "#include \"b.h\"\nint x = acme::g();\n"),
            ("c.cpp", "#define W\n#include \"b.h\"\nint y = acme::acme::g();\n"),
        ],
    );
    let (_compile_scratch, _compile_tree, compiled) =
        compile_with("l1-v9-naive", &naive, None, &[]);
    compiled.unwrap();
    assert_rejected("l1-v9-naive", verify_rule("l1-v9-naive", &rule(), &files, &naive));
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DW"]), ("a.cpp", &[])];
    let a2 = "#include \"b.h\"\n#ifdef W\nint y = legacy::legacy::g();\n#else\nint x = legacy::g();\n#endif\n";
    let files = [("b.h", b), ("a.cpp", a2)];
    let lp = pin_loop("l1-v9b-only-path-same-tu", &rule(), "", &files, Some(obs));
    assert_refused_then_kept("l1-v9b", &lp, &refused, &files, Some(obs));
}

// Review 243 SF-1 (known limit; fails closed): a refusal the map writes
// (`inline_mismatch`; `blocks.rs`) is no block refusal of the fold, so
// WP-243's `round_refuses` does not see it and Pass 5b reads that round's sides,
// although the round is never applied and its pins join the stay set next round
// (`09` §11.3). `spec/migrate.md` kind 3 records the limit; the full fix is for whoever
// applies an accepted round to raise the error from the fold's collision data
// (`FoldOutput::provisional_collisions` is a step toward it).

const WP243_ACME_DEP: &str = "#pragma once\ninline namespace acme {\nint x;\n}\n";

/// Review 243 SF-1 (known limit; fails closed, a spurious error). `a.cpp` holds one
/// `static_assert` beside the staying `S` (block 1) and one beside `f` (block 2), which
/// moves in round 1. The map would refuse `inline_mismatch` at block 2, pinning
/// `legacy::f()`, but the fold runs first and sees no refusal of its own, so round 1
/// fails `content_key_split` (block 1's copy stays, block 2's moves). Controls: with the
/// map's pin given by hand both copies stay and the loop converges; without the copy
/// beside `S`, round 1 refuses `inline_mismatch` and round 2 converges. Asserts today's
/// error.
#[test]
fn known_limit_wp243_map_refusal_round_reads_collision() {
    let a = "#include \"dep/acme.h\"\n\
             namespace legacy {\nstruct S { int s; };\nstatic_assert(sizeof(int) >= 2);\n}\n\
             namespace legacy {\nstatic_assert(sizeof(int) >= 2);\ninline int f() { return 1; }\n}\n";
    let files = [("dep/acme.h", WP243_ACME_DEP), ("a.cpp", a)];
    let lp = pin_loop("wp243-map-collision", &rule(), "stay legacy::S\n", &files, None);
    let at = |n| a.match_indices("static_assert(").nth(n).unwrap().0;
    assert!(
        matches!(&lp.end, End::FoldError(e) if e.contains("content_key_split")
            && e.contains(&format!("a.cpp@{} and moves at ", at(0)))
            && e.contains(&format!("a.cpp@{}, and the fold", at(1)))),
        "{:?}",
        lp.end
    );
    assert_eq!(lp.rounds, 1, "the error is read in round 1: {:?}", lp.refusals);

    // The control: the pin the map would add, given by hand: both copies stay.
    let lp2 = pin_loop(
        "wp243-map-collision-pinned",
        &rule(),
        "stay legacy::S\nstay legacy::f()\n",
        &files,
        None,
    );
    assert_converged("wp243-map-collision-pinned", &lp2, None);
    assert_eq!(lp2.rounds, 1, "{:?}", lp2.refusals);

    // Control 2: no copy beside `S`: round 1 refuses `inline_mismatch` at the map, and
    // round 2, with `legacy::f()` pinned, converges.
    let a3 = "#include \"dep/acme.h\"\n\
              namespace legacy {\nstruct S { int s; };\n}\n\
              namespace legacy {\nstatic_assert(sizeof(int) >= 2);\ninline int f() { return 1; }\n}\n";
    let files3 = [("dep/acme.h", WP243_ACME_DEP), ("a.cpp", a3)];
    let lp3 = pin_loop("wp243-map-nocopy", &rule(), "stay legacy::S\n", &files3, None);
    assert_converged("wp243-map-nocopy", &lp3, None);
    assert_eq!(lp3.rounds, 2, "{:?}", lp3.refusals);
    assert!(
        lp3.refusals[0]
            .iter()
            .any(|r| r.starts_with("refuse(inline_mismatch) ") && r.ends_with(" pin legacy::f()")),
        "{:?}",
        lp3.refusals
    );
}

// ---------------------------------------------------------------------------
// WP-252 (design 195-Ka §2.2, rule H-F; §11 A1). Production folds `Unwired`: no
// stayer is covered, so a root that is not kept and holds a stayer anywhere in its
// subtree refuses `stay_not_honoured`, pinning its subtree movers across every view;
// one round stays them and the root is kept. Each case has a dependency (`dep/u.h`,
// never rewritten) that names the stayer by its old path, so an image that moved the
// stayer would not compile. The bug class (`docs/wp/WP-252.md` scope 4): a stayer under
// a root that is not kept, with neither a run nor a refusal.

/// `#pragma once` header defining `use_dep()` as `e`.
fn dep_use(e: &str) -> String {
    format!("#pragma once\ninline int use_dep() {{ return {e}; }}\n")
}

/// Runs the loop, then asserts round 1 is exactly `refused` and round 2 keeps every
/// file as written, and the image compiles.
fn h_f_case(name: &str, policy: &str, files: &[(&str, &str)], refused: &[&str], obs: Obs<'_>) {
    let lp = pin_loop(name, &rule(), policy, files, obs);
    assert_refused_then_kept(name, &lp, refused, files, obs);
}

#[test]
fn h_f_mixed_root_unwired_refuses_stay_not_honoured() {
    // inv-111 `zz_h1` (`ErrorHandling.h:19`): `K` stays (its `g` is declared only), `use`
    // moves. Before WP-252 the root was renamed whole: `main_use` names `legacy::K`, which
    // the image no longer declared, and clang rejected it.
    // `use` takes no `K`, which would keep it with `K` (WP-346).
    let a = "namespace legacy {\nclass K { public: int g(); };\ninline int use(int v) { return v; }\n}\n\
             int main_use(legacy::K &k) { return legacy::use(k.g()); }\n";
    let files = [("a.cpp", a)];
    let lp = pin_loop("h-f-zz-h1", &rule(), "", &files, None);
    assert_refused_then_kept(
        "h-f-zz-h1",
        &lp,
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::use(int)"],
        &files,
        None,
    );
    assert_verified(
        "h-f-zz-h1",
        verify_wa_k1(
            "h-f-zz-h1",
            &files,
            &lp.last.as_ref().unwrap().actual_post,
            "kept legacy::K\nkept legacy::use(int)\n",
        ),
    );
}

#[test]
fn h_f_pins_are_subtree_movers_of_every_view() {
    // `ma()` is read only under `-DA`: the refusal pins it too (the members fact merged
    // over every observer), so one refused round cures, in either observer order.
    let a = "#include \"dep/u.h\"\nnamespace legacy {\ninline int s() { return 0; }\n#ifdef A\n\
             inline int ma() { return 1; }\n#endif\ninline int m() { return 2; }\n}\n";
    let files = [("dep/u.h", "#pragma once\n"), ("a.cpp", a)];
    for (i, obs) in both_orders(&["-DA"], &[]).iter().enumerate() {
        h_f_case(
            &format!("h-f-views-{i}"),
            "stay legacy::s()\n",
            &files,
            // (Pins in key order.)
            &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::ma(), legacy::m()"],
            Some(obs),
        );
    }
}

#[test]
fn h_f_nested_opening_stayer() {
    let u = dep_use("legacy::sub::s()");
    let a = "namespace legacy {\nnamespace sub {\ninline int s() { return 0; }\n}\n\
             inline int k() { return 2; }\n}\n#include \"dep/u.h\"\nint ua() { return legacy::k() + use_dep(); }\n";
    h_f_case(
        "h-f-nested",
        "stay legacy::sub::s()\n",
        &[("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k()"],
        None,
    );
    // The nested opening is a header's own opening, `#include`d at member level: its
    // members are the includer's root's, so the root (in `a.cpp`) refuses.
    let sub = "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n";
    let a = "namespace legacy {\n#include \"sub.h\"\n}\n#include \"dep/u.h\"\n\
             int ua() { return legacy::sub::f() + use_dep(); }\n";
    h_f_case(
        "h-f-nested-header",
        "stay legacy::sub::s()\n",
        &[("sub.h", sub), ("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::sub::f()"],
        None,
    );
    // Two levels down, the header holding the middle opening.
    let u = dep_use("legacy::mid::in::s()");
    let sub = "namespace mid {\nnamespace in {\ninline int s() { return 2; }\n}\ninline int f() { return 1; }\n}\n";
    let a = "namespace legacy {\n#include \"sub.h\"\n}\n#include \"dep/u.h\"\n\
             int ua() { return legacy::mid::f() + use_dep(); }\n";
    h_f_case(
        "h-f-nested-header-2",
        "stay legacy::mid::in::s()\n",
        &[("sub.h", sub), ("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::mid::f()"],
        None,
    );
    // A member-level `#include` of a header with no opening, inside a nested opening.
    let u = dep_use("legacy::sub::s()");
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int k() { return 2; }\n}\n\
             #include \"dep/u.h\"\nint ua() { return legacy::k() + use_dep(); }\n";
    h_f_case(
        "h-f-nested-include",
        "stay legacy::sub::s()\n",
        &[("inc.h", inc), ("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k(), legacy::sub::m()"],
        None,
    );
}

/// Variant probes of WP-252's bug class across files: the stayer is all a
/// member-level `#include` (or a header's own opening) brings into the root, or the
/// mover sits in an unnamed namespace, or the stayer's header is a separate root.
#[test]
fn h_f_stayer_reached_through_another_file() {
    let u = dep_use("legacy::s()");
    let tail = "#include \"dep/u.h\"\nint ua() { return use_dep(); }\n";
    // y1: a member-level `#include` of a header with no opening, every unit staying.
    let a = format!(
        "namespace legacy {{\n#include \"inc.h\"\ninline int k() {{ return 2; }}\n}}\n{tail}"
    );
    h_f_case(
        "h-f-y1",
        "stay legacy::s()\n",
        &[("inc.h", "inline int s() { return 0; }\n"), ("dep/u.h", &u), ("a.cpp", &a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k()"],
        None,
    );
    // y2: the same with the header's own all-stayer opening.
    let us = dep_use("legacy::sub::s()");
    let a = format!(
        "namespace legacy {{\n#include \"sub.h\"\ninline int k() {{ return 2; }}\n}}\n{tail}"
    );
    h_f_case(
        "h-f-y2",
        "stay legacy::sub::s()\n",
        &[
            ("sub.h", "namespace sub {\ninline int s() { return 0; }\n}\n"),
            ("dep/u.h", &us),
            ("a.cpp", &a),
        ],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k()"],
        None,
    );
    // y3 (control): the included stayer is the root's only unit: kept, no refusal.
    let a = format!("namespace legacy {{\n#include \"inc.h\"\n}}\n{tail}");
    let files = [
        ("inc.h", "inline int s() { return 0; }\n"),
        ("dep/u.h", u.as_str()),
        ("a.cpp", a.as_str()),
    ];
    let lp = pin_loop("h-f-y3", &rule(), "stay legacy::s()\n", &files, None);
    assert_eq!((&lp.end, lp.rounds, post(&lp, "a.cpp")), (&End::Converged, 1, a.clone()));
    // y4 (control): the stayer's header is a root of its own (kept); `a.cpp`'s root is
    // all movers and renamed.
    let sub =
        "#pragma once\nnamespace legacy {\nnamespace sub {\ninline int s() { return 0; }\n}\n}\n";
    let a = format!(
        "#include \"sub.h\"\nnamespace legacy {{\ninline int k() {{ return 2; }}\n}}\n{tail}"
    );
    let files = [("sub.h", sub), ("dep/u.h", us.as_str()), ("a.cpp", a.as_str())];
    let lp = pin_loop("h-f-y4", &rule(), "stay legacy::sub::s()\n", &files, None);
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{:?}", lp.refusals);
    assert_eq!(post(&lp, "sub.h"), sub);
    assert_eq!(post(&lp, "a.cpp"), a.replace("namespace legacy {", "namespace acme {"));
    image_compiles("h-f-y4", &lp, None);
    // y5: an out-of-line member of a staying class whose definition is another
    // header's root.
    let h = "#pragma once\nnamespace legacy {\nstruct S { int f() const; };\n}\n";
    let a = format!(
        "#include \"h.h\"\nnamespace legacy {{\nint S::f() const {{ return 1; }}\ninline int k() {{ return 2; }}\n}}\n{tail}"
    );
    h_f_case(
        "h-f-y5",
        "stay legacy::S\n",
        &[("h.h", h), ("dep/u.h", &dep_use("legacy::S{}.f()")), ("a.cpp", &a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::k()"],
        None,
    );
    // y6: the only mover is in an unnamed namespace, beside an empty inline one.
    let a = format!(
        "namespace legacy {{\ninline namespace v1 {{\n}}\ninline int s() {{ return 0; }}\nnamespace {{\n\
         inline int k() {{ return 2; }}\n}}\n}}\n{tail}"
    );
    h_f_case(
        "h-f-y6",
        "stay legacy::s()\n",
        &[("dep/u.h", &u), ("a.cpp", &a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::(anonymous namespace)::k()"],
        None,
    );
}

#[test]
fn h_f_linkage_block_stayer() {
    let u = dep_use("legacy::s()");
    let a = "namespace legacy {\nextern \"C++\" {\ninline int s() { return 0; }\n}\ninline int k() { return 2; }\n}\n\
             #include \"dep/u.h\"\nint ua() { return legacy::k() + use_dep(); }\n";
    h_f_case(
        "h-f-linkage",
        "stay legacy::s()\n",
        &[("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k()"],
        None,
    );
    // A linkage block in a nested opening.
    let u = dep_use("legacy::sub::s()");
    let a = "namespace legacy {\nnamespace sub {\nextern \"C++\" {\ninline int s() { return 0; }\n}\n}\n\
             inline int k() { return 2; }\n}\n#include \"dep/u.h\"\nint ua() { return legacy::k() + use_dep(); }\n";
    h_f_case(
        "h-f-linkage-nested",
        "stay legacy::sub::s()\n",
        &[("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::k()"],
        None,
    );
}

#[test]
fn h_f_out_of_line_member_of_stayer() {
    // Review 195-e `w-e1`: `S` stays; its member is defined out of line in a second
    // opening beside a mover.
    let u = dep_use("legacy::S{}.f()");
    let a = "namespace legacy { struct S { constexpr int f() const; }; }\n\
             namespace legacy { constexpr int S::f() const { return 1; } constexpr int m = 0; }\n\
             #include \"dep/u.h\"\nconstexpr int u() { return legacy::S{}.f() + legacy::m; }\nstatic_assert(u() == 1);\n";
    h_f_case(
        "h-f-ool",
        "stay legacy::S\n",
        &[("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::m"],
        None,
    );
}

#[test]
fn h_f_friend_first_function() {
    // Review 195-e `w-e4`: `g` is first declared as a friend, then defined in a second
    // opening beside a mover.
    let u = dep_use("legacy::g(1)");
    let a = "namespace legacy { struct S { friend constexpr int g(int); }; }\n\
             namespace legacy { constexpr int g(int x) { return x; } constexpr int m = 0; }\n\
             #include \"dep/u.h\"\nconstexpr int u() { return legacy::g(1) + legacy::m; }\nstatic_assert(u() == 1);\n";
    h_f_case(
        "h-f-friend",
        "stay legacy::g(int)\n",
        &[("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::m"],
        None,
    );
}

#[test]
fn h_f_forward_declaration_of_stayer() {
    // The `MD5.h` shape: a dependency's class template forward-declared in an owned
    // opening beside a mover (S1, no policy).
    let dep = "#pragma once\nnamespace legacy {\ntemplate <unsigned N> class SmallString { public: int n() { return N; } };\n}\n";
    // The movers take no class of `legacy`, which would keep them with it (WP-346).
    let a = "#include \"dep/ss.h\"\nnamespace legacy {\ntemplate <unsigned N> class SmallString;\n\
             inline int md5(int n) { return n; }\n}\n\
             int ua(legacy::SmallString<32> &s) { return legacy::md5(s.n()); }\n";
    h_f_case(
        "h-f-fwd-template",
        "",
        &[("dep/ss.h", dep), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::md5(int)"],
        None,
    );
    // A plain class.
    let dep = "#pragma once\nnamespace legacy {\nclass K { public: int g() { return 1; } };\n}\n";
    let a = "#include \"dep/k.h\"\nnamespace legacy {\nclass K;\ninline int k(int v) { return v; }\n}\n\
             int ua(legacy::K &x) { return legacy::k(x.g()); }\n";
    h_f_case(
        "h-f-fwd-class",
        "",
        &[("dep/k.h", dep), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::k(int)"],
        None,
    );
}

#[test]
fn h_f_s7_guide_tied_to_staying_primary() {
    // The deduction guide stays with its primary (S7) and is written in a second
    // opening beside a mover.
    let u = dep_use("sizeof(legacy::P(1))");
    let a = "namespace legacy {\ntemplate <class T> struct P { P(T) {} };\n}\n\
             namespace legacy {\ntemplate <class T> P(T) -> P<T>;\ninline int k() { return 1; }\n}\n\
             #include \"dep/u.h\"\nint ua() { return legacy::k() + use_dep(); }\n";
    h_f_case(
        "h-f-guide",
        "stay legacy::P\n",
        &[("dep/u.h", &u), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:4:1 pin legacy::k()"],
        None,
    );
}

#[test]
fn h_f_closure_holder() {
    // Review 193-d `d6-closure-holder`: `rf`'s requires-clause lambda has no key, and
    // the closure holder `mk` stays with `caller` (no policy); `mk` shares `v.h`'s
    // opening with the mover `K`. Before WP-252 that opening was renamed whole, moving
    // the stayer `mk`. From WP-252 it refuses `stay_not_honoured` pinning `K`.
    let rf = "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";
    let x = format!("#pragma once\nnamespace legacy {{\n{rf}}}\n");
    let v = "#pragma once\n#include \"x.h\"\nnamespace legacy {\ninline auto mk = [] { return 0; };\nstruct K { int v; };\n}\n";
    let c = "#include \"v.h\"\nnamespace legacy {\nint caller() { return rf(mk); }\n}\n";
    let files = [("x.h", x.as_str()), ("v.h", v), ("c.cpp", c)];
    let lp = pin_loop("h-f-closure", &rule(), "", &files, None);
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 2), "{:?}", lp.refusals);
    assert_eq!(
        lp.refusals[0],
        BTreeSet::from(["refuse(stay_not_honoured) v.h:3:1 pin legacy::K".to_owned()]),
        "{:?}",
        lp.refusals
    );
    // `v.h` and `x.h` are kept. `caller` moves (its root has no stayer); WP-249's
    // writer requalifies its unqualified uses of the kept `rf` and `mk` (rung 3),
    // and the image compiles.
    assert_eq!((post(&lp, "x.h"), post(&lp, "v.h")), (x.clone(), v.to_owned()));
    assert_eq!(
        post(&lp, "c.cpp"),
        "#include \"v.h\"\nnamespace acme {\nint caller() { return ::legacy::rf(::legacy::mk); }\n}\n"
    );
    let (_compile_scratch, _compile_tree, compiled) =
        compile("h-f-closure", &lp.last.as_ref().unwrap().actual_post, None);
    compiled.unwrap();
}

/// Review 252 probes p1 and p1b: a nested opening written by a macro inside the root.
/// Whole (`SUB` writes `namespace sub { ... }`), its stayer makes the root refuse
/// `stay_not_honoured`; as braces (`BEGIN_SUB` ... `END_SUB`), the root's opening is
/// refused `macro_body` too, the site saying both. One round keeps it either way.
#[test]
fn h_f_macro_written_nested_opening() {
    let u = dep_use("legacy::sub::s()");
    let tail = "#include \"dep/u.h\"\nint ua() { return use_dep(); }\n";
    let a = format!(
        "#define SUB namespace sub {{ inline int s() {{ return 0; }} }}\n\
         namespace legacy {{\nSUB\ninline int k() {{ return 2; }}\n}}\n{tail}"
    );
    h_f_case(
        "h-f-macro-nested",
        "stay legacy::sub::s()\n",
        &[("dep/u.h", &u), ("a.cpp", &a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::k()"],
        None,
    );
    let a = format!(
        "#define BEGIN_SUB namespace sub {{\n#define END_SUB }}\n\
         namespace legacy {{\nBEGIN_SUB\ninline int s() {{ return 0; }}\nEND_SUB\ninline int k() {{ return 2; }}\n}}\n{tail}"
    );
    h_f_case(
        "h-f-macro-nested-braces",
        "stay legacy::sub::s()\n",
        &[("dep/u.h", &u), ("a.cpp", &a)],
        &[
            "refuse(macro_body) a.cpp:3:1 pin legacy::k()",
            "refuse(stay_not_honoured) a.cpp:3:1 pin legacy::k()",
        ],
        None,
    );
}

/// Review 252 probe p10b: the stayer sits in an `export { }` block inside the root, in
/// a module interface unit. The block is a member level like a linkage block: the root
/// refuses `stay_not_honoured` pinning `k`, and the pinned run keeps it.
#[test]
fn h_f_export_block_stayer() {
    let a = "export module m;\nnamespace legacy {\nexport {\ninline int s() { return 0; }\n}\ninline int k() { return 2; }\n}\n";
    h_f_case(
        "h-f-export-block",
        "stay legacy::s()\n",
        &[("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::k()"],
        None,
    );
}

/// Review 252 probe p14 (195-Ka §2.2, D-skip): the root's only mover is in a group only
/// one observer reads. Its stayer refuses the root, pinning that mover (the members
/// fact merged over every observer), in either observer order; one round cures. With
/// only the observer that skips the group, the root has no parsed mover: D-skip makes
/// it `AllStayers` and it is kept, in one round.
#[test]
fn h_f_every_mover_in_a_group_one_observer_reads() {
    let u = dep_use("legacy::s()");
    let a = "namespace legacy {\ninline int s() { return 0; }\n#ifdef A\ninline int m() { return 1; }\n#endif\n}\n\
             #include \"dep/u.h\"\nint ua() { return use_dep(); }\n";
    let files = [("dep/u.h", u.as_str()), ("a.cpp", a)];
    for (i, obs) in both_orders(&["-DA"], &[]).iter().enumerate() {
        h_f_case(
            &format!("h-f-group-{i}"),
            "stay legacy::s()\n",
            &files,
            &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::m()"],
            Some(obs),
        );
    }
    let obs: [(&str, &[&str]); 1] = [("a.cpp", &[])];
    let lp = pin_loop("h-f-group-none", &rule(), "stay legacy::s()\n", &files, Some(&obs));
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{:?}", lp.refusals);
    assert_eq!(post(&lp, "a.cpp"), a);
    image_compiles("h-f-group-none", &lp, Some(&obs));
}

/// Review 195-e P2-1, `n-e13` and `n-e14` (design 195r S2; 195-Ka §11 A1): a block
/// with no parsed mover, `Mixed` only through an unread skipped group, was renamed
/// and refused `pin none`. D-skip keeps it; n-e14's mover in a separate block moves.
#[test]
fn n_e13_n_e14_an_all_stayer_block_with_an_unread_group_is_kept() {
    let h = "#pragma once\nnamespace legacy {\nconstexpr int y = 1;\n#ifdef NEVER_DEFINED\nint z;\n#endif\n}\n";
    let a = "#include \"h.h\"\nint ua() { return legacy::y; }\n";
    let files = [("h.h", h), ("a.cpp", a)];
    let lp = pin_loop("n-e13", &rule(), "stay legacy::y\n", &files, None);
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{:?}", lp.refusals);
    assert_eq!((post(&lp, "h.h"), post(&lp, "a.cpp")), (h.to_owned(), a.to_owned()));
    image_compiles("n-e13", &lp, None);
    let h2 = format!("{h}namespace legacy {{\nconstexpr int m = 0;\n}}\n");
    // (`m` is not used outside its root: this driver plans blocks, it does not
    // requalify uses.)
    let a = "#include \"h.h\"\nint ua() { return legacy::y; }\n";
    let files = [("h.h", h2.as_str()), ("a.cpp", a)];
    let lp = pin_loop("n-e14", &rule(), "stay legacy::y\n", &files, None);
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{:?}", lp.refusals);
    assert_eq!(
        post(&lp, "h.h"),
        format!("{h}namespace acme {{\nconstexpr int m = 0;\n}}\n"),
        "n-e14: the all-stayer block is kept, the mover's block renamed"
    );
    image_compiles("n-e14", &lp, None);
}

/// Review 195-e P2-2, `n-e8`: a mover written only inside `extern "C++" {}` beside a
/// stayer. It was refused `pin none`; H-F pins it from the members fact and cures.
#[test]
fn n_e8_a_mover_inside_a_linkage_block_is_pinned() {
    let a = "namespace legacy { constexpr int y = 1; extern \"C++\" { constexpr int m = 0; } }\n\
             int ua() { return legacy::y + legacy::m; }\n";
    h_f_case(
        "n-e8",
        "stay legacy::y\n",
        &[("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::m"],
        None,
    );
}

#[test]
fn d_skip_all_stayers_with_unread_group_is_kept() {
    // inv-111 `zz_h2` (`ABIBreak.cpp:12`): the parsed member is a dependency's (S1); the
    // other alternative is a group no reading read. Before WP-252 the group made the
    // block `Mixed` and it was renamed (clang accepted the wrong image).
    let dep = "#pragma once\nnamespace legacy {\nextern int Off;\n}\n";
    let a =
        "#include \"dep/abi.h\"\nnamespace legacy {\n#if 0\nint On;\n#else\nint Off;\n#endif\n}\n";
    let files = [("dep/abi.h", dep), ("a.cpp", a)];
    let lp = pin_loop("d-skip-zz-h2", &rule(), "", &files, None);
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{:?}", lp.refusals);
    assert_eq!(post(&lp, "a.cpp"), a);
    image_compiles("d-skip-zz-h2", &lp, None);
}

#[test]
fn d_skip_mixed_keeps_mixed() {
    // A parsed mover beside the stayer: `Mixed` whatever the skipped group, so H-F refuses.
    let dep = "#pragma once\nnamespace legacy {\nextern int Off;\n}\n";
    let a = "#include \"dep/abi.h\"\nnamespace legacy {\n#if 0\nint On;\n#else\nint Off;\n#endif\n\
             inline int m() { return 1; }\n}\n";
    h_f_case(
        "d-skip-mixed",
        "",
        &[("dep/abi.h", dep), ("a.cpp", a)],
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::m()"],
        None,
    );
}

#[test]
fn d_skip_all_movers_unchanged() {
    // No stayer: the block moves whole, skipped group and all.
    // (No use outside the root: this driver plans blocks, it does not requalify uses.)
    let a = "namespace legacy {\n#if 0\nint On;\n#else\nint Off;\n#endif\n}\n";
    let files = [("a.cpp", a)];
    let lp = pin_loop("d-skip-movers", &rule(), "", &files, None);
    assert_converged("d-skip-movers", &lp, None);
    assert_eq!(lp.rounds, 1);
    assert!(
        post(&lp, "a.cpp").starts_with("namespace acme {\n#if 0\nint On;\n"),
        "{}",
        post(&lp, "a.cpp")
    );
}

#[test]
fn d_skip_nested_opening() {
    // The nested opening's only text is a group no reading read; the root's only parsed
    // member stays: the root is kept, nested opening and all.
    let dep = "#pragma once\nnamespace legacy {\nextern int Off;\n}\n";
    let a = "#include \"dep/abi.h\"\nnamespace legacy {\nint Off;\nnamespace a {\n#if 0\nint x;\n#endif\n}\n}\n";
    let files = [("dep/abi.h", dep), ("a.cpp", a)];
    let lp = pin_loop("d-skip-nested", &rule(), "", &files, None);
    assert_eq!((&lp.end, lp.rounds), (&End::Converged, 1), "{:?}", lp.refusals);
    assert_eq!(post(&lp, "a.cpp"), a);
    image_compiles("d-skip-nested", &lp, None);
}

// ---------------------------------------------------------------------------
// WP-250 (inv-111 D1): nested-refusal check climbs lexical opening, not first
// declaration (`docs/wp/WP-250.md`).

fn pre_image(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    files.iter().map(|&(p, t)| (p.to_owned(), t.as_bytes().to_vec())).collect()
}

// WP-252 integration round (merge of WP-250). WP-250's shapes put the stayer
// inside the member-level refusal (`include_split` of `#include "inc.h"`, or
// `macro_body` of `PAIR`) under the renamed second opening of the root. From WP-252
// rule H-F refuses that root `stay_not_honoured` first, in BOTH wraps modes: under
// `Unwired` no stayer is covered, and under `Wired` a stayer inside a refused member
// span has no run (WP-252 deviation 2; the K6a ruling of review 252 finding 1). The
// root is kept, so the nested-opening loop of `plan_blocks` never runs there. Each
// such test therefore pins the H-F answer in both modes, with a dependency naming the
// stayer and clang 19's proof that renaming the root whole is wrong.
//
// The path WP-250 fixed (`lexical_ctx`, not `ctx()`, at `blocks.rs` `plan_blocks`'s
// nested loop and in `nested_opening_decision`) stays reachable when the renamed root
// holds no stayer: a two-view header's nested opening whose member is a stayer only in
// the other observer's view (the shape of `sf_b2_nested_opening_read_under_two_views_
// fails_closed`). `wp250_two_view_*` pin it in both modes; they kill WP-250's mutants
// M1a and M1b, and `wp250_nested_opening_decision_reopened_cpp17_nested_component`'s
// counters kill M2.

const BOTH_WRAPS: [Wraps; 2] = [Wraps::Unwired, Wraps::Wired];

/// `files` with `dep/u.h` (never rewritten) naming the stayer `stayer` by its old
/// path, `#include`d at the end of `tu`, so an image that moved it does not compile.
fn with_dep_naming<'a>(
    files: &[(&'a str, &'a str)],
    tu: &str,
    stayer: &str,
) -> Vec<(&'a str, String)> {
    let mut out: Vec<(&'a str, String)> = files
        .iter()
        .map(|&(p, t)| {
            let t = if p == tu {
                format!("{t}#include \"dep/u.h\"\nint ua() {{ return use_dep(); }}\n")
            } else {
                t.to_owned()
            };
            (p, t)
        })
        .collect();
    out.push(("dep/u.h", dep_use(stayer)));
    out
}

fn as_refs<'a>(files: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    files.iter().map(|(p, t)| (*p, t.as_str())).collect()
}

/// A WP-250 shape whose renamed root holds the stayer, under rule H-F: the
/// pre-image compiles; renaming the root opening at `tu`'s line `root_line` whole
/// is rejected by Clang because the dependency names the stayer by its old path.
/// Unwired pins the root. Wired checks the local pin and, for an inline opening,
/// the subsequent map refusal. Both final images must compile.
#[allow(
    clippy::too_many_arguments,
    reason = "one WP-250 shape, its stayer and its expected refusal"
)]
fn wp250_h_f_kept(
    name: &str,
    r: &MigrateRule,
    policy: &str,
    files: &[(&str, &str)],
    tu: &str,
    stayer: &str,
    root_line: usize,
    refused: &[&str],
    wired_span_and_map_pins: Option<(&str, Option<&str>)>,
) {
    let owned = with_dep_naming(files, tu, stayer);
    let files = as_refs(&owned);
    let pre = pre_image(&files);
    let (_compile_scratch, _compile_tree, compiled) = compile(&format!("{name}-pre"), &pre, None);
    compiled.unwrap();
    // The whole rename the root would get without H-F (the old map's M3 half).
    let mut naive = pre.clone();
    let text = String::from_utf8(naive[tu].clone()).unwrap();
    let from = MigrateRule::format_path(&r.from);
    let to = MigrateRule::format_path(&r.to);
    let (old_leaf, new_leaf) = (from.rsplit("::").next().unwrap(), to.rsplit("::").next().unwrap());
    let renamed: Vec<String> = text
        .split_inclusive('\n')
        .enumerate()
        .map(|(i, l)| {
            if i + 1 == root_line {
                l.replacen(&format!("namespace {old_leaf}"), &format!("namespace {new_leaf}"), 1)
            } else {
                l.to_owned()
            }
        })
        .collect();
    assert_ne!(renamed.concat(), text, "{name}: line {root_line} opens no `{old_leaf}`");
    naive.insert(tu.to_owned(), renamed.concat().into_bytes());
    let (_compile_scratch, _compile_tree, compiled) =
        compile(&format!("{name}-naive"), &naive, None);
    assert!(compiled.is_err(), "{name}: renaming the root whole must not compile");
    let tag = format!("{name}-Unwired");
    let lp = pin_loop_wraps(&tag, r, policy, &files, None, Wraps::Unwired);
    assert_refused_then_kept(&tag, &lp, refused, &files, None);

    let tag = format!("{name}-Wired");
    let lp = pin_loop_wraps(&tag, r, policy, &files, None, Wraps::Wired);
    let Some((span, map)) = wired_span_and_map_pins else {
        assert_refused_then_kept(&tag, &lp, refused, &files, None);
        return;
    };
    let pin = |name: &str| {
        BTreeSet::from([format!("refuse(stay_not_honoured) {tu}:{root_line}:1 pin {name}")])
    };
    let mut rounds = vec![pin(span)];
    if let Some(mover) = map {
        rounds.push(pin(mover));
    }
    rounds.push(BTreeSet::new());
    assert_eq!(
        (&lp.end, lp.rounds, &lp.refusals),
        (&End::Converged, rounds.len(), &rounds),
        "{tag}"
    );
    image_compiles(&tag, &lp, None);
    if map.is_some() {
        assert_eq!(post(&lp, tu), text, "{tag}");
    } else {
        let image = post(&lp, tu);
        assert!(image.contains(&format!("namespace {new_leaf} {{")), "{tag}: {image}");
        assert!(image.contains(&format!("namespace {old_leaf} {{")), "{tag}: {image}");
        for &(path, pre) in &files {
            if path != tu && !path.starts_with("dep/") {
                assert_eq!(post(&lp, path), pre, "{tag}: {path}");
            }
        }
    }
}

/// WP-250 repro: `sub` is first declared in the first opening of `legacy` (kept:
/// every unit stays); the second opening of `legacy` reopens `sub` with a
/// member-level `#include "inc.h"` that declares a stayer and a mover. Until WP-252
/// the second opening was renamed and its member-level refusal failed the run closed
/// (`unplanned_refusal` at `a.cpp:7:1`). From WP-252 the root holds the stayer and
/// refuses `stay_not_honoured` (both modes) pinning its movers; the pinned run keeps
/// it. Also the one-opening control (until WP-252 `unplanned_refusal` at `a.cpp:3:1`).
#[test]
fn wp250_nested_member_refusal_in_a_reopened_nested_namespace() {
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\ninline int k() { return 0; }\nnamespace sub { inline int t() { return 3; } }\n}\nnamespace legacy {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n";
    wp250_h_f_kept(
        "wp250-repro",
        &rule(),
        "stay legacy::k()\nstay legacy::sub::t()\nstay legacy::sub::s()\n",
        &[("inc.h", inc), ("a.cpp", a)],
        "a.cpp",
        "legacy::sub::s()",
        5,
        &["refuse(stay_not_honoured) a.cpp:5:1 pin legacy::m2(), legacy::sub::m()"],
        Some(("legacy::sub::m()", None)),
    );

    // One-opening control.
    let a_ctrl = "namespace legacy {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n";
    wp250_h_f_kept(
        "wp250-ctrl",
        &rule(),
        "stay legacy::sub::s()\n",
        &[("inc.h", inc), ("a.cpp", a_ctrl)],
        "a.cpp",
        "legacy::sub::s()",
        1,
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::m2(), legacy::sub::m()"],
        Some(("legacy::sub::m()", None)),
    );
}

/// WP-250 reverse case: first opening of `legacy` (declaring `sub` first) is
/// renamed, while the second opening of `legacy` (reopening `sub` with a member-level
/// `include_split` refusal) is NOT renamed (both refused-then-kept via a macro-written
/// root and directly kept as `AllStayers` across two observers). Must NOT emit a
/// spurious `unplanned_refusal` by climbing `sub.ctx()` to the renamed first opening.
#[test]
fn wp250_reopened_nested_first_opening_renamed_later_kept() {
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    // Sub-case A (single TU): first `legacy` is AllMovers (renamed), second `legacy`
    // is macro-opened (refused `macro_body` on round 1 -> kept on round 2).
    let a = "#define OPEN_LEGACY namespace legacy {\n\
             namespace legacy {\ninline int m1() { return 1; }\nnamespace sub { inline int m_t() { return 3; } }\n}\n\
             OPEN_LEGACY\nnamespace sub {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n";
    let files = [("inc.h", inc), ("a.cpp", a)];
    let (_compile_scratch, _compile_tree, compiled) =
        compile("wp250-rev-a-pre", &pre_image(&files), None);
    compiled.unwrap();
    let lp = pin_loop("wp250-rev-a", &rule(), "stay legacy::sub::s()\n", &files, None);
    assert_converged("wp250-rev-a", &lp, None);
    assert_eq!(lp.rounds, 2, "{:?}", lp.refusals);
    assert!(
        lp.refusals[0].iter().any(|r| r.starts_with("refuse(macro_body) ")),
        "{:?}",
        lp.refusals
    );
    let post_a = String::from_utf8(lp.last.as_ref().unwrap().actual_post["a.cpp"].clone()).unwrap();
    assert!(post_a.contains("namespace acme {\ninline int m1()"), "{post_a}");
    assert!(post_a.contains("#define OPEN_LEGACY namespace legacy {"), "{post_a}");

    // Sub-case B (two observers): in `a.cpp`, the second opening of `legacy` is
    // literally `AllStayers` (kept on round 1) while `h.h`'s `namespace sub` carries
    // a member refusal in the basis from `b.cpp` (whose root is refused `macro_body`).
    let h = "namespace sub {\n#ifdef WITH_INC\n#include \"inc.h\"\n#else\ninline int k2() { return 0; }\n#endif\n}\n";
    let a2 = "namespace legacy {\ninline int m1() { return 1; }\nnamespace sub { inline int m_t() { return 3; } }\n}\n\
              namespace legacy {\ninline int k1() { return 0; }\n#include \"h.h\"\n}\n";
    let b2 = "#define OPEN_LEGACY namespace legacy {\nOPEN_LEGACY\n#include \"h.h\"\ninline int m2() { return 2; }\n}\n";
    let files2 = [("inc.h", inc), ("h.h", h), ("a.cpp", a2), ("b.cpp", b2)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &[]), ("b.cpp", &["-DWITH_INC"])];
    let (_compile_scratch, _compile_tree, compiled) =
        compile("wp250-rev-b-pre", &pre_image(&files2), Some(obs));
    compiled.unwrap();
    let lp2 = pin_loop(
        "wp250-rev-b",
        &rule(),
        "stay legacy::k1()\nstay legacy::sub::k2()\nstay legacy::sub::s()\n",
        &files2,
        Some(obs),
    );
    assert_converged("wp250-rev-b", &lp2, Some(obs));
    assert_eq!(lp2.rounds, 2, "{:?}", lp2.refusals);
    let post_a2 =
        String::from_utf8(lp2.last.as_ref().unwrap().actual_post["a.cpp"].clone()).unwrap();
    assert!(post_a2.contains("namespace acme {\ninline int m1()"), "{post_a2}");
    assert!(post_a2.contains("namespace legacy {\ninline int k1()"), "{post_a2}");
}

/// WP-250 sweep site 2 (`blocks.rs::nested_opening_decision`): `a` and `b` are first
/// declared in `a.cpp`, then reopened in `h.h` via C++17 `namespace a::b { ... }`
/// inside a renamed `namespace legacy` while `h.h` is also included at global scope
/// (views disagree -> block-level `include_split` refusal at `(h.h, 0)`). Checking
/// `lexical_ctx(b)` finds `a` in `h.h` (same opening start) and skips inner component
/// `b`; checking semantic `ctx()` finds the first `a` in `a.cpp` (different file) and
/// erroneously emits a duplicate `refuse` claim (`m4.m1a.refused == 2`, `votes == 2`).
/// Round 1 has no stayer, so the root is renamed and the counters hold in both wraps
/// modes (they kill WP-250's mutant M2).
///
/// WP-252: round 1 pins `x()`, which `h.h`'s opening inside the second root then
/// holds. Under `Unwired` (production) that root refuses `stay_not_honoured` in round
/// 2 pinning `m()`, and round 3 keeps the second root. Wired can retain the include
/// in round 2, leaving `m()` on the moved side.
#[test]
fn wp250_nested_opening_decision_reopened_cpp17_nested_component() {
    let h = "namespace a::b {\ninline int x() { return 0; }\n}\n";
    let a = "#include \"h.h\"\n\
             namespace legacy {\nnamespace a { namespace b { inline int t() { return 1; } } }\n}\n\
             namespace legacy {\n#include \"h.h\"\ninline int m() { return 2; }\n}\n";
    let files = [("h.h", h), ("a.cpp", a)];
    let (_compile_scratch, _compile_tree, compiled) =
        compile("wp250-site2-pre", &pre_image(&files), None);
    compiled.unwrap();

    for wraps in BOTH_WRAPS {
        let tag = format!("wp250-site2-plan-{wraps:?}");
        let (_plan_scratch, _plan_tree, plan) =
            plan_observer_wraps(&tag, &rule(), &files, "a.cpp", wraps);
        let plan = plan.unwrap();
        let refused_count =
            plan.counters.iter().find(|c| c.name == "m4.m1a.refused").map_or(0, |c| c.value);
        assert_eq!(
            refused_count, 1,
            "{tag}: inner component `b` of `namespace a::b` must not emit a second refusal: {:?}",
            plan.counters
        );
        let refuse_claims: Vec<_> = plan
            .edits
            .claims
            .iter()
            .filter(|c| c.stance == slip_model::edits::Stance::Refuse)
            .collect();
        assert_eq!(refuse_claims.len(), 1, "{tag}: {refuse_claims:?}");
        assert_eq!(
            refuse_claims[0].votes, 1,
            "{tag}: refuse claim must have exactly 1 vote (not 2 from inner component `b`): \
             {refuse_claims:?}"
        );
    }

    let r1 = BTreeSet::from(["refuse(include_split) h.h:1:1 pin legacy::a::b::x()".to_owned()]);
    let lp = pin_loop("wp250-site2-loop", &rule(), "", &files, None);
    let r2 = BTreeSet::from(["refuse(stay_not_honoured) a.cpp:5:1 pin legacy::m()".to_owned()]);
    assert_eq!(
        (&lp.end, lp.rounds, &lp.refusals[..]),
        (&End::Converged, 3, &[r1.clone(), r2, BTreeSet::new()][..]),
        "wp250-site2-loop"
    );
    // The first opening (`t` moves) is renamed; the second (`x` pinned) is kept.
    assert_eq!(post(&lp, "h.h"), h);
    assert_eq!(post(&lp, "a.cpp"), a.replacen("namespace legacy {", "namespace acme {", 1));
    image_compiles("wp250-site2-loop", &lp, None);

    // Wired wraps the pinned header reading and lets the adjacent function move.
    let lp = pin_loop_wraps("wp250-site2-wired", &rule(), "", &files, None, Wraps::Wired);
    assert_eq!(
        (&lp.end, lp.rounds, &lp.refusals[..]),
        (&End::Converged, 2, &[r1, BTreeSet::new()][..]),
        "wp250-site2-wired"
    );
    assert_eq!(post(&lp, "h.h"), h);
    assert_eq!(post(&lp, "a.cpp").matches("namespace acme {").count(), 3);
    image_compiles("wp250-site2-wired", &lp, None);
}

/// WP-250 adversarial variant 1: 3-level nested reopened namespace (`legacy::a::b`),
/// testing the inner step `cur = ast.decls.lexical_ctx(x)` (not just the first step).
/// Until WP-252: `unplanned_refusal` at `a.cpp:8:1`. From WP-252: H-F at the root.
#[test]
fn wp250_variant_three_level_nested_reopened() {
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\ninline int k() { return 0; }\nnamespace a { namespace b { inline int t() { return 3; } } }\n}\n\
             namespace legacy {\nnamespace a {\nnamespace b {\n#include \"inc.h\"\n}\n}\ninline int m2() { return 2; }\n}\n";
    wp250_h_f_kept(
        "wp250-v1",
        &rule(),
        "stay legacy::k()\nstay legacy::a::b::t()\nstay legacy::a::b::s()\n",
        &[("inc.h", inc), ("a.cpp", a)],
        "a.cpp",
        "legacy::a::b::s()",
        5,
        &["refuse(stay_not_honoured) a.cpp:5:1 pin legacy::m2(), legacy::a::b::m()"],
        Some(("legacy::a::b::m()", None)),
    );
}

/// WP-250 adversarial variant 2: `inline namespace sub` reopened across two root
/// openings (first kept, second renamed with `#include "inc.h"`). Until WP-252:
/// `unplanned_refusal` at `a.cpp:7:1`. From WP-252: H-F at the root.
#[test]
fn wp250_variant_inline_nested_reopened() {
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\ninline int k() { return 0; }\ninline namespace sub { inline int t() { return 3; } }\n}\n\
             namespace legacy {\ninline namespace sub {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n";
    wp250_h_f_kept(
        "wp250-v2",
        &rule(),
        "stay legacy::k()\nstay legacy::t()\nstay legacy::s()\n",
        &[("inc.h", inc), ("a.cpp", a)],
        "a.cpp",
        "legacy::s()",
        5,
        &["refuse(stay_not_honoured) a.cpp:5:1 pin legacy::m2(), legacy::m()"],
        Some(("legacy::m()", Some("legacy::m2()"))),
    );
}

/// WP-250 adversarial variant 3: C++17 nested-namespace definitions
/// (`namespace legacy::sub { ... }` and `namespace legacy { namespace a::b { ... } }`)
/// reopened after a kept first opening. Until WP-252: `unplanned_refusal` at
/// `a.cpp:6:1` (form A) and `a.cpp:7:1` (form B). From WP-252: H-F at the root.
#[test]
fn wp250_variant_cpp17_nested_namespace_reopened() {
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    // Form A: `namespace legacy::sub { #include "inc.h" }`
    let a1 = "namespace legacy {\ninline int k() { return 0; }\nnamespace sub { inline int t() { return 3; } }\n}\n\
              namespace legacy::sub {\n#include \"inc.h\"\n}\n";
    wp250_h_f_kept(
        "wp250-v3a",
        &rule(),
        "stay legacy::k()\nstay legacy::sub::t()\nstay legacy::sub::s()\n",
        &[("inc.h", inc), ("a.cpp", a1)],
        "a.cpp",
        "legacy::sub::s()",
        5,
        &["refuse(stay_not_honoured) a.cpp:5:1 pin legacy::sub::m()"],
        None,
    );

    // Form B: `namespace legacy { namespace a::b { #include "inc.h" } ... }`
    let a2 = "namespace legacy {\ninline int k() { return 0; }\nnamespace a::b { inline int t() { return 3; } }\n}\n\
              namespace legacy {\nnamespace a::b {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n";
    wp250_h_f_kept(
        "wp250-v3b",
        &rule(),
        "stay legacy::k()\nstay legacy::a::b::t()\nstay legacy::a::b::s()\n",
        &[("inc.h", inc), ("a.cpp", a2)],
        "a.cpp",
        "legacy::a::b::s()",
        5,
        &["refuse(stay_not_honoured) a.cpp:5:1 pin legacy::m2(), legacy::a::b::m()"],
        Some(("legacy::a::b::m()", None)),
    );
}

/// WP-250 adversarial variant 4: macro-written member refusal (`macro_body`) inside
/// a reopened nested namespace under the second opening of `legacy`. Until WP-252:
/// `unplanned_refusal` (`macro_body`) at `a.cpp:8:1`. From WP-252: H-F at the root.
#[test]
fn wp250_variant_macro_member_refusal_in_reopened_nested() {
    let a = "#define PAIR inline int s() { return 0; } inline int m() { return 1; }\n\
             namespace legacy {\ninline int k() { return 0; }\nnamespace sub { inline int t() { return 3; } }\n}\n\
             namespace legacy {\nnamespace sub {\nPAIR\n}\ninline int m2() { return 2; }\n}\n";
    wp250_h_f_kept(
        "wp250-v4",
        &rule(),
        "stay legacy::k()\nstay legacy::sub::t()\nstay legacy::sub::s()\n",
        &[("a.cpp", a)],
        "a.cpp",
        "legacy::sub::s()",
        6,
        &["refuse(stay_not_honoured) a.cpp:6:1 pin legacy::sub::m(), legacy::m2()"],
        Some(("legacy::sub::m()", None)),
    );
}

/// WP-250 adversarial variant 5: first declaration of `legacy` and `legacy::sub` in
/// header `first.h` (kept), reopened in `a.cpp` with `#include "inc.h"`. Until
/// WP-252: `unplanned_refusal` at `a.cpp:4:1`. From WP-252: H-F at the root.
#[test]
fn wp250_variant_cross_header_first_decl_reopened_in_tu() {
    let first = "#pragma once\nnamespace legacy {\ninline int k() { return 0; }\nnamespace sub { inline int t() { return 3; } }\n}\n";
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "#include \"first.h\"\nnamespace legacy {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n";
    wp250_h_f_kept(
        "wp250-v5",
        &rule(),
        "stay legacy::k()\nstay legacy::sub::t()\nstay legacy::sub::s()\n",
        &[("first.h", first), ("inc.h", inc), ("a.cpp", a)],
        "a.cpp",
        "legacy::sub::s()",
        2,
        &["refuse(stay_not_honoured) a.cpp:2:1 pin legacy::m2(), legacy::sub::m()"],
        Some(("legacy::sub::m()", None)),
    );
}

/// WP-250 adversarial variant 6: multi-component `--from legacy::mid --to legacy::newmid`
/// with nested `sub` reopened across two `mid` openings (first kept, second renamed).
/// Until WP-252: `unplanned_refusal` at `a.cpp:8:1`. From WP-252: H-F at the root.
#[test]
fn wp250_variant_multi_component_from_reopened_nested() {
    let inc = "inline int s() { return 0; }\ninline int m() { return 1; }\n";
    let a = "namespace legacy {\nnamespace mid {\ninline int k() { return 0; }\nnamespace sub { inline int t() { return 3; } }\n}\n\
             namespace mid {\nnamespace sub {\n#include \"inc.h\"\n}\ninline int m2() { return 2; }\n}\n}\n";
    let r = MigrateRule::parse("legacy::mid", "legacy::newmid").unwrap();
    wp250_h_f_kept(
        "wp250-v6",
        &r,
        "stay legacy::mid::k()\nstay legacy::mid::sub::t()\nstay legacy::mid::sub::s()\n",
        &[("inc.h", inc), ("a.cpp", a)],
        "a.cpp",
        "legacy::mid::sub::s()",
        6,
        &["refuse(stay_not_honoured) a.cpp:6:1 pin legacy::mid::m2(), legacy::mid::sub::m()"],
        Some(("legacy::mid::sub::m()", None)),
    );
}

/// WP-252 integration round: WP-250's path with a renamed root that holds no stayer,
/// so rule H-F does not keep it. `sub.h`'s opening is `legacy::w::sub` in `a.cpp`
/// (its `s` asked to stay, so `a.cpp`'s root refuses `stay_not_honoured`) and
/// `legacy::sub` in `b.cpp`, where it sits in the SECOND opening of `legacy`; the first
/// (kept: `k` and `sub::t` stay) declares `legacy` and `sub` first. The member `s`
/// (`sub.h:3:1`) is read two ways, so the fold refuses it `include_split` at member
/// level. `b.cpp`'s second root is renamed, and climbing `lexical_ctx` from `sub.h`'s
/// opening reaches it: the run fails closed (`unplanned_refusal` at `sub.h:3:1`) in
/// both wraps modes. Climbing `ctx()` (WP-250's mutant M1a) reaches the kept first
/// opening and drops the refusal. With `k` and `t` movers too, both of `b.cpp`'s
/// openings are renamed and the control fails closed whichever way it climbs.
#[test]
fn wp250_two_view_member_refusal_in_a_reopened_nested_namespace() {
    let sub = "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n";
    let a = "namespace legacy {\nnamespace w {\n#include \"sub.h\"\n}\n}\n";
    let b = "namespace legacy {\ninline int k() { return 0; }\nnamespace sub { inline int t() { return 3; } }\n}\n\
             namespace legacy {\n#include \"sub.h\"\ninline int m2() { return 2; }\n}\n";
    let files = [("sub.h", sub), ("a.cpp", a), ("b.cpp", b)];
    let (_compile_scratch, _compile_tree, compiled) =
        compile("wp250-tv-pre", &pre_image(&files), None);
    compiled.unwrap();
    for (tag, policy) in [
        ("wp250-tv", "stay legacy::k()\nstay legacy::sub::t()\nstay legacy::w::sub::s()\n"),
        ("wp250-tv-ctrl", "stay legacy::w::sub::s()\n"),
    ] {
        for wraps in BOTH_WRAPS {
            let tag = format!("{tag}-{wraps:?}");
            let lp = pin_loop_wraps(&tag, &rule(), policy, &files, None, wraps);
            assert_unplanned(&tag, &lp, "sub.h:3:1", "include_split");
            assert_eq!(lp.rounds, 1, "{tag}");
        }
    }
}

/// [`wp250_two_view_member_refusal_in_a_reopened_nested_namespace`] one level deeper:
/// `sub.h`'s opening sits in `b.cpp`'s reopened `legacy::a`, itself in the second
/// opening of `legacy`. The climb's first step reaches the second `a` opening, and
/// only its inner step (`cur = lexical_ctx(x)`) reaches the renamed root: `ctx()`
/// there (WP-250's mutant M1b) reaches the kept first opening and drops the refusal.
#[test]
fn wp250_two_view_three_level_member_refusal_in_a_reopened_nested_namespace() {
    let sub = "namespace sub {\ninline int f() { return 1; }\ninline int s() { return 2; }\n}\n";
    let a = "namespace legacy {\nnamespace w {\nnamespace a {\n#include \"sub.h\"\n}\n}\n}\n";
    let b = "namespace legacy {\ninline int k() { return 0; }\nnamespace a { inline int t() { return 3; } }\n}\n\
             namespace legacy {\nnamespace a {\n#include \"sub.h\"\n}\ninline int m2() { return 2; }\n}\n";
    let files = [("sub.h", sub), ("a.cpp", a), ("b.cpp", b)];
    let (_compile_scratch, _compile_tree, compiled) =
        compile("wp250-tv3-pre", &pre_image(&files), None);
    compiled.unwrap();
    for wraps in BOTH_WRAPS {
        let tag = format!("wp250-tv3-{wraps:?}");
        let lp = pin_loop_wraps(
            &tag,
            &rule(),
            "stay legacy::k()\nstay legacy::a::t()\nstay legacy::w::a::sub::s()\n",
            &files,
            None,
            wraps,
        );
        assert_unplanned(&tag, &lp, "sub.h:3:1", "include_split");
        assert_eq!(lp.rounds, 1, "{tag}");
    }
}

/// WP-295 D-A (`spec/migrate.md` §8.3, §11.8; WD4): `b.cpp` keeps `f(1)` in the
/// moving `t` (it finds the owned `f(long)`, which moves along); `c.cpp` replaces
/// it (it finds the dependency's `f(int)`, which stays). The `contested` site
/// pins the movers the `replace` names: its holder `t` (the found `f(int)` is a
/// dependency's, no mover). Before D-A the `replace` named no subject and the
/// site was `pin none`. Staying `t` turns the vote around (`b.cpp` replaces, as
/// its found `f(long)` moves away), and that `contested` site pins `f(long)`;
/// staying both, the site is kept.
#[test]
fn contested_replace_pins_holder_and_found() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int f(long) { return 1; } }\n"),
        ("use.h", "#pragma once\nnamespace legacy { inline int t() { return f(1); } }\n"),
        ("b.cpp", "#include \"own.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n"),
        (
            "c.cpp",
            "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"use.h\"\nint c() { return legacy::t(); }\n",
        ),
    ];
    let obs: &[(&str, &[&str])] = &[("b.cpp", &[]), ("c.cpp", &[])];
    let res =
        run_inline_case("wp295-da", rule(), "", &files, &[], "refused", &[], Some(obs)).unwrap();
    let contested: Vec<&String> =
        res.rendered_refusals.iter().filter(|l| l.starts_with("refuse(contested)")).collect();
    assert_eq!(
        contested,
        ["refuse(contested) use.h:2:44 pin legacy::t()"],
        "{:?}",
        res.rendered_refusals
    );
    // Round 2: `t` stays. `b.cpp` now replaces (the found `f(long)` moves away from
    // the staying `t`) and `c.cpp` keeps: contested again, pinning the found mover.
    let r2 = run_inline_case(
        "wp295-da-r2",
        rule(),
        "stay legacy::t()\n",
        &files,
        &[],
        "refused",
        &[],
        Some(obs),
    )
    .unwrap();
    let contested: Vec<&String> =
        r2.rendered_refusals.iter().filter(|l| l.starts_with("refuse(contested)")).collect();
    assert_eq!(
        contested,
        ["refuse(contested) use.h:2:44 pin legacy::f(long)"],
        "{:?}",
        r2.rendered_refusals
    );
    // Round 3: both stay; every observer keeps the site.
    let cured = run_inline_case(
        "wp295-da-cured",
        rule(),
        "stay legacy::t()\nstay legacy::f(long)\n",
        &files,
        &[],
        "refused",
        &[],
        Some(obs),
    )
    .unwrap();
    assert!(
        !cured.rendered_refusals.iter().any(|l| l.starts_with("refuse(contested)")),
        "{:?}",
        cured.rendered_refusals
    );
}

/// WP-295 D-A at global scope (review of WP-295, SF-3, probe `zz295p-da3`): the
/// contested `legacy::f(1)` sits in the global `t()`, so there is no holder unit;
/// `b.cpp` finds the owned `f(long)` (a mover, it replaces) and `c.cpp` the
/// dependency's `f(int)` (it keeps). The site pins the found mover `f(long)` and
/// nothing name-wide (the member `S::f` is not pinned: §11.9 (3) runs only when (1)
/// has no mover). Before D-A it was `pin none`.
#[test]
fn contested_replace_at_global_scope_pins_the_found_mover() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        (
            "own.h",
            "#pragma once\nnamespace legacy { inline int f(long) { return 1; } \
             struct S { int f() { return 2; } }; }\n",
        ),
        ("use.h", "#pragma once\ninline int t() { return legacy::f(1); }\n"),
        ("b.cpp", "#include \"own.h\"\n#include \"use.h\"\nint b() { return t(); }\n"),
        (
            "c.cpp",
            "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"use.h\"\nint c() { return t(); }\n",
        ),
    ];
    let obs: &[(&str, &[&str])] = &[("b.cpp", &[]), ("c.cpp", &[])];
    let res =
        run_inline_case("wp295-da-global", rule(), "", &files, &[], "refused", &[], Some(obs))
            .unwrap();
    let contested: Vec<&String> =
        res.rendered_refusals.iter().filter(|l| l.starts_with("refuse(contested)")).collect();
    assert_eq!(
        contested,
        ["refuse(contested) use.h:2:25 pin legacy::f(long)"],
        "{:?}",
        res.rendered_refusals
    );
}

use common::case_scratch;
