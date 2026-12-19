//! WP-284: one acceptance for every consumer (`spec/verify.md` §7.4). Every
//! image of units `wp342` and `wp345` also goes through the script form
//! (`slip map --transform`, `slip reduce`, `slip check --edits --declared`):
//! an edit set that turns `pre/` into `post/`, checked under the fixture's
//! rule. Each wrong image is refused there too, each right twin accepted:
//! by outcome where `slip verify` puts its observer in the tier, strictly
//! where it verifies.
//!
//! `slip rename` renames a function or a variable; every image here
//! relocates a namespace (a `relocate` rule), which the rename form cannot
//! express.

use std::path::{Path, PathBuf};

use slip_model::edits::{Piece, tiers};
use slip_model::editset::{Edit, EditSet, SCHEME, SetState};
use slip_model::hash::content_digest;
use slip_model::{Digest, FileRef};

use super::{Out, case_scratch::Scratch, common, fixtures, parse_fixture, path_str, slip};

/// What the check form must conclude of an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// `state verified`, `tier strict`.
    Strict,
    /// `state verified_by_outcome`, `tier by_outcome`.
    ByOutcome,
    /// `state not_verified`, `tier not_accepted`, exit 1.
    Refused,
}

/// `resource/examples/<file>` of the repository.
fn example(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resource/examples").join(file)
}

/// An accepted set of round 1 of `plan` and `transform` replacing each
/// file of `pre/` with its `post/` text in one edit.
fn whole_files(plan: Digest, transform: Digest, pre: &Path, post: &Path) -> EditSet {
    let mut names: Vec<_> =
        std::fs::read_dir(pre).expect("pre/").map(|e| e.expect("an entry").file_name()).collect();
    names.sort();
    let mut files = Vec::new();
    let mut edits = Vec::new();
    for name in names {
        let before = std::fs::read(pre.join(&name)).expect("a pre file");
        let after = std::fs::read(post.join(&name)).expect("the post file of each pre file");
        if before == after {
            continue;
        }
        edits.push(Edit {
            file: files.len() as u64,
            lo: 0,
            hi: before.len() as u64,
            pieces: vec![Piece::Literal(after)],
            subjects: vec![],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![],
        });
        files.push(FileRef {
            path: path_str(&pre.join(&name)).as_bytes().to_vec(),
            size: before.len() as u64,
            content: content_digest(&before),
        });
    }
    let set = EditSet {
        scheme: SCHEME,
        plan,
        round: 1,
        transform,
        basis: Digest([3; 32]),
        state: SetState::Accepted,
        files,
        subjects: vec![],
        rules: vec![],
        edits,
        groups: vec![],
        changed: vec![],
        kept: vec![],
        unresolved: vec![],
        refusals: vec![],
        reports: vec![],
        failures: vec![],
        unparsed: vec![],
        counters: vec![],
        instances: Vec::new(),
        unresolved_reasons: Vec::new(),
        insertions: slip_model::editset::SetInsertions::default(),
        pins: Vec::new(),
        residue: Vec::new(),
    };
    set.validate().unwrap_or_else(|e| panic!("the edit set is invalid: {e}"));
    set
}

fn id_of(out: &Out, key: &str) -> String {
    let v = out.value(key).unwrap_or_else(|| panic!("no `{key}` line: {}", out.stdout));
    v.split(':').next().unwrap().trim().to_owned()
}

/// The script form of the fixture `rel`: the round of a script that edits
/// nothing (`rename_member.cpp` of a name no unit declares) gives the
/// transform; its `check` is given the set of [`whole_files`] and the
/// declared changes of the fixture's rule.
fn check_form(rel: &str) -> Out {
    let work =
        Scratch::from_root(common::work_root, &format!("wp284-check-{}", rel.replace('/', "__")))
            .unwrap();
    let dir = fixtures().join(rel);
    let post = std::fs::canonicalize(dir.join("post")).expect("post/");
    let (pre, plan) = parse_fixture(rel, &work);
    let rule = std::fs::read_to_string(dir.join("rule")).expect("rule");
    std::fs::write(work.join("rule.txt"), rule).expect("rule.txt");
    let mut owned = vec!["--owned", path_str(&pre)];
    let dep = pre.join("dep");
    if dep.is_dir() {
        owned.extend(["--readonly", path_str(&dep)]);
    }
    let mut args = vec!["declare", "--plan", &plan, "--store", "store", "--from", "rule.txt"];
    args.extend(["--out", "d.decl"]);
    args.extend(&owned);
    args.extend(["--root", path_str(&pre), "--post", path_str(&post)]);
    let out = slip(&work, &args);
    assert_eq!(out.code(), Some(0), "{rel}: slip declare: {}", out.stderr);

    let script = example("rename_member.cpp");
    let mut args = vec!["map", "--plan", &plan, "--transform", path_str(&script)];
    args.extend(&owned);
    args.extend(["--store", "store", "-j", "1"]);
    args.extend(["--transform-arg", "-DRENAME_FROM=\"wp284::none::f\""]);
    args.extend(["--transform-arg", "-DRENAME_TO=\"g\""]);
    let out = slip(&work, &args);
    assert_eq!(out.code(), Some(0), "{rel}: slip map: {}", out.stderr);
    let out = slip(&work, &["reduce", "--plan", &plan, "--round", "1", "--store", "store"]);
    let reduced = id_of(&out, "edits");
    let bytes = std::fs::read(work.join("store").join("edits").join(format!("{reduced}.edts")))
        .unwrap_or_else(|e| panic!("{rel}: the reduced set: {e}: {}", out.stderr));
    let reduced = EditSet::from_bytes(&bytes).expect("an edit set");
    let set = whole_files(reduced.plan, reduced.transform, &pre, &post);
    assert!(!set.edits.is_empty(), "{rel}: the image changes no file");
    std::fs::write(work.join("image.edts"), set.to_bytes()).expect("image.edts");
    slip(
        &work,
        &[
            "check",
            "--plan",
            &plan,
            "--round",
            "1",
            "--edits",
            "image.edts",
            "--declared",
            "d.decl",
            "--store",
            "store",
            "-j",
            "1",
        ],
    )
}

fn line<'a>(out: &'a Out, prefix: &str) -> Option<&'a str> {
    out.stdout.lines().find(|l| l.starts_with(prefix))
}

/// The check form of `rel` concludes `want`: its state, its tier line
/// and its exit status.
fn assert_check_form(rel: &str, want: Want) {
    let out = check_form(rel);
    let shown = format!("{rel}: {:?}\n{}\n{}", out.code(), out.stdout, out.stderr);
    let (state, tier, code) = match want {
        Want::Strict => ("state verified", "tier strict: ", 0),
        Want::ByOutcome => ("state verified_by_outcome", "tier by_outcome: ", 0),
        Want::Refused => ("state not_verified", "tier not_accepted: ", 1),
    };
    assert!(out.stdout.lines().any(|l| l == state), "{shown}");
    assert!(line(&out, "tier ").is_some_and(|l| l.starts_with(tier)), "{shown}");
    assert_eq!(out.code(), Some(code), "{shown}");
}

macro_rules! check_forms {
    ($($name:ident => $rel:literal, $want:ident;)*) => {
        $(
            #[test]
            fn $name() {
                assert_check_form($rel, Want::$want);
            }
        )*
        /// Every image of the check form.
        const CHECKED: &[&str] = &[$($rel),*];
    };
}

check_forms! {
    wp284_check_wp342_c1_control => "wp342/c1-control", ByOutcome;
    wp284_check_wp342_c2_seed_seq => "wp342/c2-seed-seq", ByOutcome;
    wp284_check_wp342_c3_base_clause_keyed => "wp342/c3-base-clause-keyed", Strict;
    wp284_check_wp342_j6_causes_each_side => "wp342/j6-causes-each-side", ByOutcome;
    wp284_check_wp342_j7_unheld_post => "wp342/j7-unheld-post", Refused;
    wp284_check_wp342_j8_unheld_pre => "wp342/j8-unheld-pre", Refused;
    wp284_check_wp342_j9_unit_pre_only => "wp342/j9-unit-pre-only", Refused;
    wp284_check_wp342_j10_unit_post_only => "wp342/j10-unit-post-only", Refused;
    wp284_check_wp342_w2_forced_emission => "wp342/w2-forced-emission", Refused;
    wp284_check_wp342_w3_partial_flip => "wp342/w3-partial-flip", Refused;
    wp284_check_wp342_w4_candidate_added => "wp342/w4-candidate-added", Refused;
    wp284_check_wp342_w5_callee_flip => "wp342/w5-callee-flip", Refused;
    wp284_check_wp345_a1_operator_candidate_left => "wp345/a1-operator-candidate-left", Strict;
    wp284_check_wp345_a2_converting_ctor_candidate_left =>
        "wp345/a2-converting-ctor-candidate-left", Strict;
    wp284_check_wp345_a4_range_for_candidate_left =>
        "wp345/a4-range-for-candidate-left", Refused;
    wp284_check_wp345_w3_operator_callee_changed => "wp345/w3-operator-callee-changed", Refused;
    wp284_check_wp345_w5_template_dependent_callee_changed =>
        "wp345/w5-template-dependent-callee-changed", Refused;
    wp284_check_wp345_w6_template_range_for_callee_changed =>
        "wp345/w6-template-range-for-callee-changed", Refused;
}

/// Every image of `wp342` and `wp345` has a check-form test.
#[test]
fn wp284_every_wp342_and_wp345_image_has_a_check_form() {
    let mut found = Vec::new();
    for unit in ["wp342", "wp345"] {
        for probe in std::fs::read_dir(fixtures().join(unit)).expect("a unit") {
            let probe = probe.expect("an entry");
            if probe.file_type().expect("a type").is_dir() {
                found.push(format!("{unit}/{}", probe.file_name().to_string_lossy()));
            }
        }
    }
    found.sort();
    let mut listed: Vec<String> = CHECKED.iter().map(|s| (*s).to_owned()).collect();
    listed.sort();
    assert_eq!(found, listed);
}
