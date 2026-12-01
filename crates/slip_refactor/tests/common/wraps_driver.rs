//! The cure-loop driver of the WP-194 wrap tests (`relocate_wraps_fr1.rs`,
//! `relocate_wraps_fr2.rs`): runs the in-process migration driver until its pins
//! cure it, then compiles the pre-image and the final post-image with
//! `clang++-19 -std=c++20` in every `-D` view.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_kiln::tree::Tree;
use slip_model::editset::{Cause, SetState};
use slip_model::migrate::MigrateRule;

use super::migrate_driver::{CaseResult, run_inline_case};

pub fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

pub type Files = &'static [(&'static str, &'static str)];
pub type Views = &'static [(&'static str, &'static [&'static str])];

/// One check of a variant: the entity's display name as a pin renders it
/// (`legacy::m()`), its name relative to the root (`m`, `v1::m`), whether it is a
/// type, and the `-D` macro without which it is not declared (if any).
#[derive(Clone, Copy)]
pub struct Chk {
    pub display: &'static str,
    pub rel: &'static str,
    pub ty: bool,
    pub only_with: Option<&'static str>,
}

pub const fn f(display: &'static str, rel: &'static str) -> Chk {
    Chk { display, rel, ty: false, only_with: None }
}

pub const fn f_if(display: &'static str, rel: &'static str, def: &'static str) -> Chk {
    Chk { display, rel, ty: false, only_with: Some(def) }
}

pub struct Variant {
    pub class: &'static str,
    pub name: &'static str,
    pub policy: &'static str,
    pub files: Files,
    /// `None`: every `.cpp` with no flags.
    pub views: Option<Views>,
    /// The headers the check TU includes.
    pub include: &'static [&'static str],
    pub checks: &'static [Chk],
    /// Strings every one of which is among the first round's refusals.
    pub first: &'static [&'static str],
    /// The pre-image is ill-formed (the variant checks only that Slip converges
    /// without writing anything).
    pub pre_ill_formed: bool,
}

/// `clang++-19 -std=c++20 -fsyntax-only` on a check TU over `files`: `Ok` or the
/// first error line.
pub fn clang_check(
    tag: &str,
    files: &BTreeMap<String, Vec<u8>>,
    flags: &[&str],
    check: &str,
) -> String {
    let mut pairs: Vec<(String, Vec<u8>)> =
        files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    pairs.push(("zz_check.cpp".to_owned(), check.as_bytes().to_vec()));
    let refs: Vec<(&str, &[u8])> = pairs.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&super::work_root(), tag, &refs).unwrap();
    let root = tree.root();
    let out = std::process::Command::new("clang++-19")
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .arg(format!("-I{}", root.display()))
        .arg(format!("-I{}/dep", root.display()))
        .args(flags)
        .arg(root.join("zz_check.cpp"))
        .output()
        .expect("clang++-19 must be installed");
    if out.status.success() {
        return "ok".to_owned();
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().find(|l| l.contains("error:")).unwrap_or("error").to_owned();
    format!("ERR({})", line.split("error: ").nth(1).unwrap_or(&line))
}

/// The check TU for one view: every check whose macro the view defines, each
/// stayer under `legacy` and each mover under `moved_ns`.
pub fn check_tu(v: &Variant, flags: &[&str], stays: &[&str], moved_ns: &str) -> String {
    let mut s = String::new();
    for h in v.include {
        writeln!(s, "#include \"{h}\"").unwrap();
    }
    s.push_str("inline void zz_check() {\n");
    for c in v.checks {
        if let Some(d) = c.only_with
            && !flags.contains(&format!("-D{d}").as_str())
        {
            continue;
        }
        let ns = if stays.contains(&c.display) { "legacy" } else { moved_ns };
        if c.ty {
            writeln!(s, "  (void)sizeof({ns}::{});", c.rel).unwrap();
        } else {
            writeln!(s, "  (void)&{ns}::{};", c.rel).unwrap();
        }
    }
    s.push_str("}\n");
    s
}

pub fn pins_of(res: &CaseResult) -> Vec<String> {
    let mut out = Vec::new();
    for r in &res.rendered_refusals {
        if let Some(idx) = r.find(" pin ") {
            for p in r[idx + 5..].split(", ") {
                let p = p.trim();
                if !p.is_empty() && p != "none" {
                    out.push(p.to_owned());
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// `true` iff `res` is accepted, or refused only because nothing is left to
/// move (every refusal `no_edit` or `no_subject`).
pub fn converged(res: &CaseResult) -> bool {
    let Some(set) = &res.edit_set else { return false };
    res.rendered_refusals.is_empty()
        && (set.state == SetState::Accepted
            || set.refusals.iter().all(|r| matches!(r.cause, Cause::NoEdit | Cause::NoSubject)))
}

pub fn run_once(name: &str, policy: &str, files: Files, views: Option<Views>) -> CaseResult {
    run_once_with(&rule(), name, policy, files, views)
}

/// [`run_once`] under the rule `r`.
pub fn run_once_with(
    r: &MigrateRule,
    name: &str,
    policy: &str,
    files: Files,
    views: Option<Views>,
) -> CaseResult {
    run_inline_case(name, r.clone(), policy, files, &[], "verified", &[], views)
        .unwrap_or_else(|e| panic!("{name}: driver error {e}"))
}

/// The most rounds a cure loop may take before it is a failure.
pub const MAX_ROUNDS: usize = 8;

/// Runs the cure loop of WP-194 fix round 2, ruling 3 (WB3), to a fixed point:
/// each round's pins become `stay` lines of the next. Fails if a round's refusal
/// pins nothing (`pin none`), if a round pins an entity the policy already keeps
/// (the pins did not cure), or if no fixed point is reached in [`MAX_ROUNDS`].
/// Returns every round and the final policy.
pub fn cure_loop(
    name: &str,
    policy: &str,
    files: Files,
    views: Option<Views>,
) -> (Vec<CaseResult>, String) {
    cure_loop_with(&rule(), name, policy, files, views)
}

/// [`cure_loop`] under the rule `r`.
pub fn cure_loop_with(
    r: &MigrateRule,
    name: &str,
    policy: &str,
    files: Files,
    views: Option<Views>,
) -> (Vec<CaseResult>, String) {
    let rule = r;
    let mut policy = policy.to_owned();
    let mut rounds: Vec<CaseResult> = Vec::new();
    for round in 0..MAX_ROUNDS {
        let r = run_once_with(rule, &format!("{name}-r{round}"), &policy, files, views);
        assert!(r.fold_error.is_none(), "{name}: fold error {:?}", r.fold_error);
        for refusal in &r.rendered_refusals {
            assert!(
                !refusal.ends_with("pin none"),
                "{name} round {round}: a refusal pins nothing: {:?}",
                r.rendered_refusals
            );
        }
        let pins = pins_of(&r);
        let done = r.rendered_refusals.is_empty();
        if done && std::env::var_os("ZZ_VERIFY").is_some() {
            zz_review194f_verify(rule, name, &policy, files, views, &r);
        }
        rounds.push(r);
        if done {
            return (rounds, policy);
        }
        let kept: Vec<&str> = policy.lines().filter_map(|l| l.strip_prefix("stay ")).collect();
        for p in &pins {
            assert!(
                !kept.contains(&p.as_str()),
                "{name} round {round}: pins {p}, which the policy already keeps: {:?}",
                rounds[round].rendered_refusals
            );
        }
        for p in pins {
            if !policy.is_empty() && !policy.ends_with('\n') {
                policy.push('\n');
            }
            writeln!(policy, "stay {p}").unwrap();
        }
    }
    panic!(
        "{name}: no fixed point in {MAX_ROUNDS} rounds: {}",
        rounds.iter().map(|r| format!("{:?}", r.rendered_refusals)).collect::<Vec<_>>().join(" | ")
    );
}

/// One round of `name`, after checking that its cure loop reaches a fixed point
/// ([`cure_loop`]): every probe of this file is held to ruling 3 of fix round 2.
pub fn run(name: &str, policy: &str, files: Files, views: Option<Views>) -> CaseResult {
    let (mut rounds, _) = cure_loop(name, policy, files, views);
    rounds.swap_remove(0)
}

/// Runs `v` through its cure loop ([`cure_loop`]), checking that the last round
/// is accepted, then compiles the pre-image and the final post-image in every view.
/// Returns every round.
pub fn run_variant(v: &Variant) -> Vec<CaseResult> {
    run_variant_with(v, &rule(), "acme")
}

/// [`run_variant`] under the rule `r`, whose `--to` is `to` (the namespace the
/// check TU names a mover under).
#[allow(clippy::too_many_lines)]
pub fn run_variant_with(v: &Variant, r: &MigrateRule, to: &str) -> Vec<CaseResult> {
    let rule = r;
    if v.pre_ill_formed {
        let r = run_once_with(rule, &format!("fr1-{}-r0", v.name), v.policy, v.files, v.views);
        // Slip refuses to run on an observer with errors; nothing is written.
        assert!(r.fold_error.as_deref().is_some_and(|e| e.contains("has errors")), "{}", v.name);
        let pre: BTreeMap<String, Vec<u8>> =
            v.files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
        assert_eq!(r.actual_post, pre, "{}", v.name);
        eprintln!(
            "VARIANT|{}|{}|(none)|pre=ERR(ill-formed)|post=unchanged|rounds={}",
            v.class,
            v.name,
            r.fold_error.as_deref().unwrap_or("")
        );
        return vec![r];
    }
    let (rounds, policy) =
        cure_loop_with(rule, &format!("fr1-{}", v.name), v.policy, v.files, v.views);
    for want in v.first {
        assert!(
            rounds[0].rendered_refusals.iter().any(|r| r.starts_with(want)),
            "{}: first round lacks {want:?}: {:?}",
            v.name,
            rounds[0].rendered_refusals
        );
    }
    let last = rounds.last().unwrap();
    assert!(
        converged(last),
        "{}: no convergence in {} rounds: {}",
        v.name,
        rounds.len(),
        rounds
            .iter()
            .map(|r| format!(
                "{:?} {:?}",
                r.edit_set.as_ref().map(|e| e.state),
                r.rendered_refusals
            ))
            .collect::<Vec<_>>()
            .join(" | ")
    );

    // The stayers of the last round: the policy's `stay` lines.
    let stays: Vec<&str> = policy.lines().filter_map(|l| l.strip_prefix("stay ")).collect();
    let pre: BTreeMap<String, Vec<u8>> =
        v.files.iter().map(|&(k, s)| (k.to_owned(), s.as_bytes().to_vec())).collect();
    let views: Vec<&[&str]> = match v.views {
        Some(vs) => {
            let mut out: Vec<&[&str]> = Vec::new();
            for (_, fl) in vs {
                if !out.contains(fl) {
                    out.push(fl);
                }
            }
            out
        }
        None => vec![&[][..]],
    };
    let moved_ns = if last.actual_post == pre { "legacy" } else { to };
    let summary: Vec<String> = rounds
        .iter()
        .map(|r| {
            if r.rendered_refusals.is_empty() {
                "accepted".to_owned()
            } else {
                r.rendered_refusals.iter().cloned().collect::<Vec<_>>().join("; ")
            }
        })
        .collect();
    for (i, fl) in views.iter().enumerate() {
        let tag = format!("fr1-chk-{}-v{i}", v.name);
        let pre_res = clang_check(&format!("{tag}-pre"), &pre, fl, &check_tu(v, fl, &[], "legacy"));
        let all_stays: Vec<&str> = v.checks.iter().map(|c| c.display).collect();
        let post_res = clang_check(
            &format!("{tag}-post"),
            &last.actual_post,
            fl,
            &check_tu(v, fl, if moved_ns == "legacy" { &all_stays } else { &stays }, moved_ns),
        );
        eprintln!(
            "VARIANT|{}|{}|{}|pre={}|post={}|rounds={}",
            v.class,
            v.name,
            if fl.is_empty() { "(none)".to_owned() } else { fl.join(" ") },
            pre_res,
            post_res,
            summary.join(" => ")
        );
        if v.pre_ill_formed {
            assert_eq!(last.actual_post, pre, "{}: an ill-formed pre-image was changed", v.name);
        } else {
            assert_eq!(pre_res, "ok", "{}: pre-image check fails in view {fl:?}", v.name);
            assert_eq!(
                post_res,
                "ok",
                "{}: post-image check fails in view {fl:?}:\n{}",
                v.name,
                last.actual_post.iter().fold(String::new(), |mut acc, (k, b)| {
                    let _ = write!(acc, "--- {k}\n{}", String::from_utf8_lossy(b));
                    acc
                })
            );
        }
    }
    rounds
}

pub fn post(res: &CaseResult, file: &str) -> String {
    String::from_utf8_lossy(&res.actual_post[file]).into_owned()
}

/// Review 194f probe: `slip verify` (WP-220's hook) on a converged image. Prints
/// `ZZV|<name>|<outcome>`; never fails the case (the reviewer reads the lines).
pub fn zz_review194f_verify(
    rule: &MigrateRule,
    name: &str,
    policy: &str,
    files: Files,
    views: Option<Views>,
    last: &CaseResult,
) {
    let root = super::work_root().join(format!("zzv-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    let (pre_dir, post_dir) = (root.join("pre"), root.join("post"));
    for &(k, s) in files {
        let p = pre_dir.join(k);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }
    for (k, b) in &last.actual_post {
        let p = post_dir.join(k);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }
    let owned_words: Vec<(String, Vec<String>)> = views
        .unwrap_or(&[])
        .iter()
        .map(|(m, ws)| ((*m).to_owned(), ws.iter().map(|w| w.replace("@ROOT@/", "")).collect()))
        .collect();
    let word_refs: Vec<Vec<&str>> =
        owned_words.iter().map(|(_, ws)| ws.iter().map(String::as_str).collect()).collect();
    let obs: Vec<(&str, &[&str])> = match views {
        Some(_) => owned_words
            .iter()
            .zip(&word_refs)
            .map(|((m, _), ws)| (m.as_str(), ws.as_slice()))
            .collect(),
        None => files
            .iter()
            .filter(|(k, _)| k.ends_with(".cpp") && !k.starts_with("dep/"))
            .map(|&(k, _)| (k, &[][..]))
            .collect(),
    };
    let path = |p: &[Vec<u8>]| -> String {
        p.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("::")
    };
    let from = path(&rule.from);
    let (to_parent, to_leaf) = rule.to.split_at(rule.to.len() - 1);
    let mut declared =
        format!("relocate {from} => {} :: {}\n", path(to_parent), path(to_leaf));
    for l in policy.lines().filter_map(|l| l.strip_prefix("stay ")) {
        declared.push_str(&format!("kept {l}\n"));
    }
    let img = super::verify_cli::Image {
        pre: &pre_dir,
        post: &post_dir,
        observers: &obs,
        declared: &declared,
        kept_keys: &[],
        std: "c++20",
    };
    let out = super::verify_cli::verify_image(&root.join("work"), &img);
    let same = files.iter().all(|&(k, s)| last.actual_post.get(k).is_some_and(|b| b == s.as_bytes()));
    eprintln!("ZZV|{name}|identity={same}|{out:?}|declared={declared:?}");
}
