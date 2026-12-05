//! Run archived wrap fixtures on the current planner, Clang, and Slip verify.

#![allow(dead_code, reason = "the independent fixture binaries use different entry points")]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_kiln::tree::Tree;
use slip_model::editset::{Cause, SetState};
use slip_model::migrate::MigrateRule;
use slip_reduce::fold::Wraps;

use crate::common::{
    case_scratch::Scratch,
    migrate_driver::{CaseResult, run_inline_case_wraps},
    verify_cli::{self, Image, Outcome},
};
use slip_model::migrate::{Policy, PolicyKind};

pub fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

pub type Files<'a> = &'a [(&'a str, &'a str)];
pub type Views<'a> = &'a [(&'a str, &'a [&'a str])];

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

pub struct Variant<'a> {
    pub class: &'a str,
    pub name: &'a str,
    pub policy: &'a str,
    pub files: Files<'a>,
    /// `None`: every `.cpp` with no flags.
    pub views: Option<Views<'a>>,
    /// The headers the check TU includes.
    pub include: &'a [&'a str],
    pub checks: &'a [Chk],
    /// The pre-image is ill-formed and must be refused before writing edits.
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
    let mut refs: Vec<_> = files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    refs.push(("wrap_check.cpp", check.as_bytes()));
    clang_tu(tag, &refs, flags, "wrap_check.cpp")
}

fn clang_tu(tag: &str, files: &[(&str, &[u8])], flags: &[&str], main: &str) -> String {
    let scratch = case_scratch(tag);
    let tree = Tree::new(scratch.path(), "clang", files).unwrap();
    let root = tree.root();
    let out = crate::common::oracle::oracle()
        .compile()
        .current_dir(root)
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .arg(format!("-I{}", root.display()))
        .arg(format!("-I{}/dep", root.display()))
        .args(flags.iter().map(|flag| flag.replace("@ROOT@", &root.to_string_lossy())))
        .arg(root.join(main))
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
pub fn check_tu(v: &Variant<'_>, flags: &[&str], stays: &[&str], moved_ns: &str) -> String {
    let mut s = String::new();
    for h in v.include {
        writeln!(s, "#include \"{h}\"").unwrap();
    }
    s.push_str("inline void wrap_check() {\n");
    for c in v.checks {
        if let Some(d) = c.only_with
            && !flags.contains(&format!("-D{d}").as_str())
        {
            continue;
        }
        let disp_no_parens = c.display.split('(').next().unwrap_or(c.display);
        let disp_elided = c.display.replace("::v1::", "::");
        let disp_elided_no_parens = disp_elided.split('(').next().unwrap_or(&disp_elided);
        let is_stay = stays.iter().any(|&s| {
            let s_no_parens = s.split('(').next().unwrap_or(s);
            s == c.display
                || s == disp_elided
                || s_no_parens == disp_no_parens
                || s_no_parens == disp_elided_no_parens
        });
        let ns = if is_stay { "legacy" } else { moved_ns };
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

pub fn run_once(
    name: &str,
    policy: &str,
    files: Files<'_>,
    views: Option<Views<'_>>,
) -> CaseResult {
    run_once_with(&rule(), name, policy, files, views)
}

/// [`run_once`] under the rule `r`.
pub fn run_once_with(
    r: &MigrateRule,
    name: &str,
    policy: &str,
    files: Files<'_>,
    views: Option<Views<'_>>,
) -> CaseResult {
    run_once_with_rebuilt(r, name, policy, files, views, &[])
}

fn run_once_with_rebuilt(
    r: &MigrateRule,
    name: &str,
    policy: &str,
    files: Files<'_>,
    views: Option<Views<'_>>,
    rebuilt: &[&str],
) -> CaseResult {
    run_inline_case_wraps(
        name,
        r.clone(),
        policy,
        files,
        &[],
        "verified",
        &[],
        views,
        Wraps::Wired,
        rebuilt,
    )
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
    files: Files<'_>,
    views: Option<Views<'_>>,
) -> (Vec<CaseResult>, String) {
    cure_loop_with(&rule(), name, policy, files, views)
}

/// [`cure_loop`] under the rule `r`.
pub fn cure_loop_with(
    r: &MigrateRule,
    name: &str,
    policy: &str,
    files: Files<'_>,
    views: Option<Views<'_>>,
) -> (Vec<CaseResult>, String) {
    cure_until(r, name, policy, files, views, None, &[])
}

fn cure_until(
    rule: &MigrateRule,
    name: &str,
    policy: &str,
    files: Files<'_>,
    views: Option<Views<'_>>,
    terminal: Option<&str>,
    rebuilt: &[&str],
) -> (Vec<CaseResult>, String) {
    let mut policy = policy.to_owned();
    let mut rounds: Vec<CaseResult> = Vec::new();
    for round in 0..MAX_ROUNDS {
        let r = run_once_with_rebuilt(
            rule,
            &format!("{name}-r{round}"),
            &policy,
            files,
            views,
            rebuilt,
        );
        if r.input_refusal.is_some() {
            rounds.push(r);
            return (rounds, policy);
        }
        assert!(r.fold_error.is_none(), "{name}: fold error {:?}", r.fold_error);
        let empty: Vec<_> = r
            .rendered_refusals
            .iter()
            .filter_map(|refusal| refusal.ends_with("pin none").then_some(refusal.as_str()))
            .collect();
        if !empty.is_empty() {
            assert_eq!(
                empty,
                terminal.into_iter().collect::<Vec<_>>(),
                "{name} round {round}: a refusal pins nothing"
            );
            rounds.push(r);
            return (rounds, policy);
        }
        let pins = pins_of(&r);
        let done = r.rendered_refusals.is_empty();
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

fn case_scratch(tag: &str) -> Scratch {
    Scratch::from_root(crate::common::work_root, tag).unwrap()
}

/// Run the real CLI verifier on the same input images, observers, and policy.
fn verify_check(
    tag: &str,
    pre: Files<'_>,
    result: &CaseResult,
    views: Views<'_>,
    rule: &MigrateRule,
    policy: &str,
    rebuilt: &[&str],
) -> Outcome {
    let scratch = case_scratch(tag);
    let pre_files: Vec<_> = pre.iter().map(|(name, text)| (*name, text.as_bytes())).collect();
    let post_files: Vec<_> =
        result.actual_post.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
    let pre = Tree::new(scratch.path(), "pre", &pre_files).unwrap();
    let post = Tree::new(scratch.path(), "post", &post_files).unwrap();
    let policy = Policy::parse(policy).unwrap();
    let stays: Vec<_> = policy
        .entries
        .iter()
        .filter(|entry| entry.kind == PolicyKind::Stay)
        .map(|entry| entry.target.as_str())
        .collect();
    let (leaf, parent) = rule.to.split_last().expect("a target name");
    let declared = format!(
        "relocate {} => {} :: {}\n",
        MigrateRule::format_path(&rule.from),
        MigrateRule::format_path(parent),
        String::from_utf8_lossy(leaf),
    );
    let (stay_set, plan_root) = result.stay_set.as_ref().expect("a converged case has a basis");
    let pre_root = pre.root().canonicalize().unwrap();
    let from = format!("{plan_root}/");
    let to = format!("{}/", pre_root.to_string_lossy());
    let local = stay_set.local_kept.iter().map(|key| {
        let path = match key.file.strip_prefix(from.as_bytes()) {
            Some(relative) => [to.as_bytes(), relative].concat(),
            None => key.file.clone(),
        };
        slip_model::migrate::local_unit_key(&key.key, &path)
    });
    let kept: Vec<_> = stay_set.kept.iter().copied().chain(local).collect();
    // The shared verifier writes a command-string CDB. Preserve each original
    // argument, including a `-D` replacement list containing spaces.
    let words: Vec<Vec<String>> = views
        .iter()
        .map(|(_, flags)| {
            flags
                .iter()
                .map(|flag| {
                    let flag = flag.replace("@ROOT@", &pre.root().to_string_lossy());
                    format!("'{}'", flag.replace('\'', "'\\''"))
                })
                .collect()
        })
        .collect();
    let refs: Vec<Vec<&str>> =
        words.iter().map(|flags| flags.iter().map(String::as_str).collect()).collect();
    let observers: Vec<_> =
        views.iter().zip(&refs).map(|((name, _), flags)| (*name, flags.as_slice())).collect();
    let outcome = verify_cli::verify_image_with_rebuilt(
        &scratch.path().join("proof"),
        &Image {
            pre: pre.root(),
            post: post.root(),
            observers: &observers,
            declared: &declared,
            kept_keys: &kept,
            stays: &stays,
            std: "c++20",
        },
        rebuilt,
    );
    match outcome {
        Outcome::Failed(error) => Outcome::Failed(error.replace(&to, "")),
        outcome => outcome,
    }
}

fn image_digest(files: &BTreeMap<String, Vec<u8>>) -> String {
    use slip_model::hash::content_digest;
    files
        .iter()
        .map(|(name, bytes)| format!("{name}={}", content_digest(bytes)))
        .collect::<Vec<_>>()
        .join(",")
}

/// Produce an exact comparable record of the case on the unwired planner.
pub fn observe(v: &Variant<'_>) -> String {
    observe_with(v, &rule(), None)
}

pub fn observe_with(v: &Variant<'_>, rule: &MigrateRule, check: Option<&str>) -> String {
    observe_case(v, rule, check, Observation::Converged, &[])
}

pub fn observe_rebuilt(v: &Variant<'_>, rebuilt: &[&str]) -> String {
    observe_case(v, &rule(), None, Observation::Converged, rebuilt)
}

#[derive(Clone, Copy)]
enum Observation<'a> {
    Converged,
    DeclareFailure(&'a str),
    TerminalRefusal(&'a str),
}

/// Pin a specific pre-existing refusal with no actionable stay target.
pub fn observe_terminal_refusal(
    v: &Variant<'_>,
    rule: &MigrateRule,
    check: Option<&str>,
    refusal: &str,
) -> String {
    observe_case(v, rule, check, Observation::TerminalRefusal(refusal), &[])
}

/// Pin a known slip declare command failure while recording the cured image.
pub fn observe_with_declare_failure(v: &Variant<'_>, rule: &MigrateRule, error: &str) -> String {
    let command = "the run failed: slip declare: ";
    assert!(error.starts_with(command), "expected failure of the declare command");
    observe_case(v, rule, None, Observation::DeclareFailure(error), &[])
}

fn default_views(files: Files<'_>) -> Vec<(&str, &[&str])> {
    files
        .iter()
        .filter(|(name, _)| {
            std::path::Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("cpp"))
                && !name.starts_with("dep/")
        })
        .map(|(name, _)| (*name, &[][..]))
        .collect()
}

/// Check the input on paths that return before the image comparison.
pub(super) fn assert_pre_clang(v: &Variant<'_>) {
    let pre: Vec<_> = v.files.iter().map(|&(name, body)| (name, body.as_bytes())).collect();
    let defaults = default_views(v.files);
    let views = v.views.unwrap_or(&defaults);
    let failures: Vec<_> = views
        .iter()
        .enumerate()
        .filter_map(|(index, &(name, flags))| {
            let result = clang_tu(&format!("{}-{index}-pre", v.name), &pre, flags, name);
            (result != "ok").then_some((name, flags, result))
        })
        .collect();
    assert_eq!(
        !failures.is_empty(),
        v.pre_ill_formed,
        "{}: pre-image Clang with pre_ill_formed={}: {failures:?}",
        v.name,
        v.pre_ill_formed,
    );
}

fn observe_case(
    v: &Variant<'_>,
    rule: &MigrateRule,
    check: Option<&str>,
    expected: Observation<'_>,
    rebuilt: &[&str],
) -> String {
    let pre: BTreeMap<String, Vec<u8>> =
        v.files.iter().map(|&(name, body)| (name.to_owned(), body.as_bytes().to_vec())).collect();
    if v.pre_ill_formed {
        assert_pre_clang(v);
        let run = run_once_with_rebuilt(rule, v.name, v.policy, v.files, v.views, rebuilt);
        let refusal = run.input_refusal.as_ref().unwrap_or_else(|| panic!("{}", run.summary()));
        assert_eq!(run.actual_post, pre, "{}: an ill-formed input was edited", v.name);
        return format!(
            "{}\t{}\tinput-refused\t{refusal:?}\t{}",
            v.class,
            v.name,
            image_digest(&pre)
        );
    }
    let terminal = match expected {
        Observation::TerminalRefusal(refusal) => Some(refusal),
        _ => None,
    };
    let (rounds, policy) = cure_until(rule, v.name, v.policy, v.files, v.views, terminal, rebuilt);
    let result = rounds.last().unwrap();
    if let Some(refusal) = &result.input_refusal {
        assert_pre_clang(v);
        assert_eq!(result.actual_post, pre, "{}: a fold refusal wrote edits", v.name);
        let preceding: Vec<_> =
            rounds[..rounds.len() - 1].iter().map(|round| &round.rendered_refusals).collect();
        return format!(
            "{}\t{}\tfold-refused\t{preceding:?}\t{refusal:?}\t{}",
            v.class,
            v.name,
            image_digest(&pre)
        );
    }
    if let Some(refusal) = terminal {
        assert!(result.rendered_refusals.contains(refusal), "{}: terminal refusal changed", v.name);
        assert_eq!(result.actual_post, pre, "{}: a terminal refusal wrote edits", v.name);
    } else {
        assert!(converged(result), "{}: {}", v.name, result.summary());
    }
    let defaults = default_views(v.files);
    let views = v.views.unwrap_or(&defaults);
    let policy_record = Policy::parse(&policy).unwrap();
    let stays: Vec<_> = policy_record
        .entries
        .iter()
        .filter(|entry| entry.kind == PolicyKind::Stay)
        .map(|entry| entry.target.as_str())
        .collect();
    // WP-300 (design 194r §4.3): a plan that writes insertions wraps stayer runs.
    let wrapped = result.edit_set.as_ref().is_some_and(|set| !set.insertions.edits.is_empty());
    let classification = match (terminal.is_some(), rounds.len() > 1, wrapped) {
        (true, _, _) => "terminal-refused",
        (false, true, false) => "refuse-cure",
        (false, true, true) => "refuse-cure-wrap",
        (false, false, true) => "wrap",
        (false, false, false) => "rename-owner",
    };
    let states = rounds
        .iter()
        .map(|round| {
            let state = round.edit_set.as_ref().map(|set| set.state);
            format!("{state:?}:{:?}", round.rendered_refusals)
        })
        .collect::<Vec<_>>();
    let clang = clang_observers(v, &pre, &result.actual_post, views, &stays, check);
    let declare_failure = match expected {
        Observation::DeclareFailure(error) => Some(error),
        _ => None,
    };
    let verify = match (
        verify_check(v.name, v.files, result, views, rule, &policy, rebuilt),
        declare_failure,
    ) {
        (Outcome::Verified, None) => "verified".into(),
        (Outcome::Rejected(rejection), None) => format!("{:?}", rejection.lines),
        (Outcome::Failed(error), Some(expected)) => {
            assert_eq!(error, expected, "{}: declare failure changed", v.name);
            format!("declare-failed {error:?}")
        }
        (outcome, expected) => {
            panic!("{}: unexpected verification outcome {outcome:?}; expected {expected:?}", v.name)
        }
    };
    format!(
        "{}\t{}\t{classification}\t{states:?}\t{}\t{clang:?}\t{verify}",
        v.class,
        v.name,
        image_digest(&result.actual_post)
    )
}

/// What [`run_checked`] observed for a case that plans (WP-300 W1 tests).
pub struct Checked<'a> {
    /// Every round of the cure loop; the last converged.
    pub rounds: Vec<CaseResult>,
    /// The policy of the last round (the input's plus each round's pins).
    pub policy: String,
    /// The post-image of the last round.
    pub post: BTreeMap<String, Vec<u8>>,
    /// Per observer: `(main, pre, post, names)` Clang results.
    pub clang: Vec<(&'a str, String, String, String)>,
    /// `verified`, or the verifier's rejection lines.
    pub verify: String,
}

impl Checked<'_> {
    /// The post-image of `name`, as text.
    pub fn post_of(&self, name: &str) -> &str {
        std::str::from_utf8(&self.post[name]).unwrap()
    }

    /// The rendered refusals of round `i`.
    pub fn refusals(&self, i: usize) -> Vec<String> {
        self.rounds[i].rendered_refusals.iter().cloned().collect()
    }

    /// Every Clang result is `ok` (pre, post and the named checks).
    pub fn assert_clang_ok(&self) {
        for (name, pre, post, names) in &self.clang {
            assert_eq!(pre, "ok", "{name}: pre-image");
            assert_eq!(post, "ok", "{name}: post-image");
            assert!(names == "ok" || names == "unchecked", "{name}: names {names}");
        }
    }
}

/// Runs `v` under `rule` through the cure loop to a converged plan, then Clang
/// over every observer (pre, post and `v.checks`) and `slip verify` on the
/// image. Panics when the case does not plan.
pub fn run_checked<'a>(v: &Variant<'a>, rule: &MigrateRule) -> Checked<'a> {
    let pre: BTreeMap<String, Vec<u8>> =
        v.files.iter().map(|&(name, body)| (name.to_owned(), body.as_bytes().to_vec())).collect();
    let (rounds, policy) = cure_until(rule, v.name, v.policy, v.files, v.views, None, &[]);
    let result = rounds.last().unwrap();
    assert!(result.input_refusal.is_none(), "{}: {:?}", v.name, result.input_refusal);
    assert!(converged(result), "{}: {}", v.name, result.summary());
    let defaults = default_views(v.files);
    let views: Views<'a> = match v.views {
        Some(views) => views,
        None => Box::leak(defaults.into_boxed_slice()),
    };
    let policy_record = Policy::parse(&policy).unwrap();
    let stays: Vec<_> = policy_record
        .entries
        .iter()
        .filter(|entry| entry.kind == PolicyKind::Stay)
        .map(|entry| entry.target.as_str())
        .collect();
    let clang = clang_observers(v, &pre, &result.actual_post, views, &stays, None);
    let verify = match verify_check(v.name, v.files, result, views, rule, &policy, &[]) {
        Outcome::Verified => "verified".to_owned(),
        Outcome::Rejected(rejection) => format!("{:?}", rejection.lines),
        outcome @ Outcome::Failed(_) => {
            panic!("{}: unexpected verification outcome {outcome:?}", v.name)
        }
    };
    let post = result.actual_post.clone();
    Checked { rounds, policy, post, clang, verify }
}

pub(super) fn clang_observers<'a>(
    v: &Variant<'_>,
    pre: &BTreeMap<String, Vec<u8>>,
    post: &BTreeMap<String, Vec<u8>>,
    views: Views<'a>,
    stays: &[&str],
    check: Option<&str>,
) -> Vec<(&'a str, String, String, String)> {
    let unchanged = post == pre;
    let moved_ns = if unchanged { "legacy" } else { "acme" };
    let mut clang = Vec::new();
    for (index, &(name, flags)) in views.iter().enumerate() {
        let tag = format!("{}-{index}", v.name);
        let include = format!("#include \"{name}\"\n");
        let pre_result = clang_check(&format!("{tag}-pre"), pre, flags, &include);
        // Each pair uses the same observer TU and flags. Its result can be
        // reused only when every input path and its bytes are identical.
        let post_result = if unchanged {
            pre_result.clone()
        } else {
            clang_check(&format!("{tag}-post"), post, flags, &include)
        };
        let named_check = if check.is_none() && v.checks.is_empty() {
            "unchecked".to_owned()
        } else {
            let mut source = if v.checks.is_empty() {
                String::new()
            } else {
                check_tu(v, flags, stays, moved_ns)
            };
            source.push_str(check.unwrap_or(""));
            clang_check(&format!("{tag}-names"), post, flags, &source)
        };
        clang.push((name, pre_result, post_result, named_check));
    }
    clang
}
