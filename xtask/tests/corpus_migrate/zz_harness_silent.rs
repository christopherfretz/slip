//! Report shapes that the corpus harness should refuse and that end in a
//! grade or in `wrong=0`.

use super::*;
use slip_model::overlay::{Obligation, OverlaySpan, SpellingRole};
use slip_model::verdict::{Verdict, VerdictKind};
use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

fn run_args(fx: &MigrateFixture, more: &[&str]) -> (Result<bool, Failure>, String) {
    let mut args = fixture_args(fx, "1");
    args.extend(more.iter().map(|a| (*a).to_owned()));
    let mut out = Vec::new();
    let ran = migrate::run(&fx.repo, &args, &fx.env(), &mut out);
    (ran, String::from_utf8_lossy(&out).into_owned())
}

fn report_path(fx: &MigrateFixture) -> PathBuf {
    fx.stage.join("verify-report.json")
}

fn drop_field(value: &mut Value, name: &str) {
    let Value::Object(fields) = value else { unreachable!() };
    fields.retain(|(k, _)| k != name);
}

fn outcomes(out: &str) -> String {
    out.lines().filter(|l| l.contains("outcomes (") || l.contains("corpus migrate:")).collect()
}

fn grade(report: &Value) -> Option<VerifyVerdict> {
    let unit = summary_unit("a");
    parse_fixture_verdicts(report, &[&unit]).map(|mut v| v.remove("a").unwrap())
}

fn waived(rows: &[(&str, &str, i128)]) -> Value {
    Value::Array(
        rows.iter()
            .map(|&(cause, kind, keys)| {
                object(&[
                    ("cause", Value::Str(cause.into())),
                    ("kind", Value::Str(kind.into())),
                    ("keys", Value::Int(keys)),
                ])
            })
            .collect(),
    )
}

fn with_waived(findings: i128, rows: Option<Value>) -> Value {
    let mut report = nomination_report(findings, findings);
    let Value::Array(tier) = edit_field(&mut report, "verified_by_outcome") else { unreachable!() };
    if let Some(rows) = rows {
        *edit_field(&mut tier[0], "waived") = rows;
    }
    report
}

/// `slip verify` always writes `waived`, and section 49 never has an empty
/// one. A row without a waiver for its findings is not one it wrote.
#[test]
fn zz_a_row_that_waives_nothing_is_refused() {
    assert!(grade(&with_waived(3, Some(waived(&[("s/unaccounted", "deduction", 3)])))).is_some());
    let accepted: Vec<_> = [
        ("absent", with_waived(3, None)),
        ("empty", with_waived(3, Some(Value::Array(vec![])))),
        ("short", with_waived(3, Some(waived(&[("s/unaccounted", "deduction", 1)])))),
    ]
    .iter()
    .filter(|(_, report)| grade(report).is_some())
    .map(|(name, _)| *name)
    .collect();
    assert!(accepted.is_empty(), "accepted: {accepted:?}");
}

/// The whole run: verify accepts by outcome a unit that Clang rejects. The
/// writer always writes `observers.verified_by_outcome`.
#[test]
fn zz_a_report_without_the_tier_count_is_refused() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["clang_rejected_tu.cpp"]);
    let (ran, out) = run_args(&fx, &[]);
    assert!(matches!(ran, Ok(false)) && out.contains(" wrong=1 "), "control: {ran:?}\n{out}");
    fs::remove_file(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap();
    let mut report = read_json(&report_path(&fx));
    drop_field(&mut report, "verified_by_outcome");
    drop_field(edit_field(&mut report, "observers"), "verified_by_outcome");
    write_json(&report_path(&fx), &report);
    let (ran, out) = run_args(&fx, &[]);
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

/// Gives the fixture's overlay a spelling role, as each real migration has.
fn with_spelling_roles(fx: &MigrateFixture) -> Digest {
    let mut summary = read_json(&fx.stage.join("summary.json"));
    let id = |v: &Value, f| Digest::from_hex(get_field(v, f).unwrap().as_str().unwrap()).unwrap();
    let (plan_id, ov) = (id(&summary, "plan"), id(&summary, "overlay"));
    let store = Store::open(&fx.stage.join("store"), Access::Exclusive).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let bytes = store.read_object(Object::Overlay, &ov).unwrap().unwrap();
    let mut overlay = Overlay::from_bytes(&bytes).unwrap();
    let file = &mut overlay.files[0];
    let span =
        OverlaySpan { pre_lo: 0, pre_hi: file.pre.size, post_lo: 0, post_hi: file.post.size };
    file.spans = vec![span];
    let key = content_digest(b"role");
    overlay.spellings = vec![Obligation { file: 0, lo: span.post_lo, hi: span.post_hi, key }];
    let observer = plan.observers.iter().map(|o| o.id).min().unwrap();
    overlay.spelling_roles = vec![SpellingRole {
        spelling: 0,
        observer,
        role: 0,
        pre_lo: span.pre_lo,
        pre_hi: span.pre_hi,
        candidate_only: false,
    }];
    let new = store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
    *edit_field(&mut summary, "overlay") = Value::Str(new.to_string());
    write_json(&fx.stage.join("summary.json"), &summary);
    new
}

/// `slip verify` writes `migration_verdicts` for each overlay with spelling
/// roles. Without the member the harness grades by the older rule and
/// accepts a unit the scoped grade refuses.
#[test]
fn zz_a_report_without_the_scoped_grades_is_refused() {
    let fx = MigrateFixture::one_edit();
    let overlay = with_spelling_roles(&fx);
    let mut report = read_json(&report_path(&fx));
    *edit_field(&mut report, "overlay") = Value::Str(overlay.to_string());
    let unit = get_field(&report, "accepting_observers").unwrap().as_array().unwrap()[0].clone();
    *edit_field(&mut report, "verdict") = Value::Str("not_verified".into());
    *edit_field(&mut report, "run_wide_failure") = Value::Bool(false);
    let mut whole = report.clone();
    *edit_field(&mut whole, "verdict") = Value::Str("verified".into());
    *edit_field(&mut whole, "migration_verdicts") = Value::Array(vec![object(&[
        ("observer", unit),
        ("verdict", Value::Str("unverified".into())),
        ("reasons", Value::Array(vec![Value::Str("coverage".into())])),
        ("sites", Value::Array(vec![])),
    ])]);
    // With the member the run does not accept the unit.
    write_json(&report_path(&fx), &whole);
    let (ran, out) = run_args(&fx, &[]);
    assert!(!out.contains(" verified=1 "), "control: {ran:?}\n{out}");
    drop_field(&mut whole, "migration_verdicts");
    write_json(&report_path(&fx), &whole);
    let (ran, out) = run_args(&fx, &[]);
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

struct Iteration {
    fx: MigrateFixture,
    store: PathBuf,
    plan: Digest,
    round: u64,
    observer: Digest,
}

impl Iteration {
    /// The tool's own judge accepts `clang_rejected_tu.cpp`: a wrong unit.
    fn planted() -> Self {
        let fx = MigrateFixture::new(false);
        let round = TOOL_JUDGE_PRE_ROUND + 1;
        install_tool_judge_verify_artifacts(&fx, round, false, false);
        let summary = read_json(&fx.stage.join("summary.json"));
        let plan =
            Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
        let unit = row_named(&summary, "main_path", "clang_rejected_tu.cpp");
        let observer =
            Digest::from_hex(get_field(unit, "observer").unwrap().as_str().unwrap()).unwrap();
        let store = fx.stage.join("store");
        let it = Self { fx, store, plan, round, observer };
        let mut shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
        let old = shard.verdict.take().unwrap();
        shard.verdict =
            Some(Verdict { kind: VerdictKind::Verified, total: 0, findings: Vec::new(), ..old });
        for c in &mut shard.counters {
            c.value = 0;
        }
        shard.validate().unwrap();
        let bytes = shard.to_bytes();
        let store = Store::open(&it.store, Access::Exclusive).unwrap();
        store.publish_shard(&it.plan, Phase::Verify, it.round, &it.observer, &bytes).unwrap();
        drop(store);
        let id = slip_model::formats::content_id(&bytes).unwrap();
        it.record(|r| {
            r.jobs.iter_mut().find(|j| j.observer == it.observer).unwrap().shard = Some(id);
        });
        it
    }

    fn shard_path(&self) -> PathBuf {
        self.store
            .join("shards")
            .join(self.plan.to_string())
            .join(format!("verify.{}", self.round))
            .join(format!("{}.shard", self.observer))
    }

    fn shard(&self) -> Vec<u8> {
        fs::read(self.shard_path()).unwrap()
    }

    fn record(&self, edit: impl FnOnce(&mut RunRecord)) {
        let path = self
            .store
            .join("runs")
            .join(self.plan.to_string())
            .join(format!("verify.{}.1.run", self.round));
        let mut record = RunRecord::from_bytes(&fs::read(&path).unwrap()).unwrap();
        edit(&mut record);
        fs::write(&path, record.to_bytes()).unwrap();
    }

    fn run(&self) -> (Result<bool, Failure>, String) {
        run_args(&self.fx, &["--iteration"])
    }
}

#[test]
fn zz_iteration_control_sees_the_wrong_unit() {
    let it = Iteration::planted();
    let (ran, out) = it.run();
    assert!(matches!(ran, Ok(false)) && out.contains(" wrong=1 "), "{ran:?}\n{out}");
}

/// The run record names a shard and the store has only half of it.
#[test]
fn zz_iteration_refuses_a_cut_verify_shard() {
    let it = Iteration::planted();
    let bytes = it.shard();
    fs::write(it.shard_path(), &bytes[..bytes.len() / 2]).unwrap();
    let (ran, out) = it.run();
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

#[test]
fn zz_iteration_refuses_a_missing_verify_shard() {
    let it = Iteration::planted();
    fs::remove_file(it.shard_path()).unwrap();
    let (ran, out) = it.run();
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

/// The shard of another run at the same address.
#[test]
fn zz_iteration_refuses_a_stale_verify_shard() {
    let it = Iteration::planted();
    let mut shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
    shard.outcome.warnings = 1;
    fs::write(it.shard_path(), shard.to_bytes()).unwrap();
    let (ran, out) = it.run();
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

/// The audit requires the jobs of its run record to cover the selection.
#[test]
fn zz_iteration_refuses_a_run_record_without_the_unit() {
    let it = Iteration::planted();
    it.record(|r| r.jobs.retain(|j| j.observer != it.observer));
    let (ran, out) = it.run();
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

/// The pre-image map shard the verdict was made against is cut short.
#[test]
fn zz_iteration_refuses_a_cut_map_shard() {
    let it = Iteration::planted();
    let path = it
        .store
        .join("shards")
        .join(it.plan.to_string())
        .join(format!("map.{TOOL_JUDGE_PRE_ROUND}"))
        .join(format!("{}.shard", it.observer));
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    let (ran, out) = it.run();
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

/// A checked publication without its round falls back to an earlier pass.
#[test]
fn zz_iteration_refuses_a_checked_publication_without_its_round() {
    let it = Iteration::planted();
    let path = it.fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    let overlay = get_field(&summary, "overlay").unwrap().clone();
    let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
    let last = rounds.last_mut().unwrap();
    *edit_field(last, "judge_passes") = Value::Array(vec![object(&[
        ("verify_round", Value::Int(i128::from(it.round))),
        ("overlay", overlay),
        ("preview", Value::Bool(false)),
    ])]);
    *edit_field(last, "publication") =
        object(&[("checked", Value::Bool(true)), ("verify_round", Value::Str("lost".into()))]);
    write_json(&path, &summary);
    let (ran, out) = it.run();
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

/// A run that judges no unit at all.
#[test]
fn zz_a_run_of_zero_units_is_not_wrong_0() {
    let fx = MigrateFixture::new(true);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "units") = Value::Array(vec![]);
    *edit_field(&mut summary, "overlay") = Value::Null;
    write_json(&path, &summary);
    let (ran, out) = run_args(&fx, &["--only", "no-such-file"]);
    assert!(!matches!(ran, Ok(true)), "{ran:?}: {}", outcomes(&out));
}

/// Verify grades the whole selection of a closed-world plan. Its rejection
/// of a unit that no judge was due for is not printed.
#[test]
fn zz_a_rejected_unit_outside_the_edited_set_is_shown() {
    let fx = MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    let path = fx.stage.join("verify-strict-report.json");
    let old = read_json(&path);
    let summary = read_json(&fx.stage.join("summary.json"));
    let unit = row_named(&summary, "main_path", "unchanged_tu.cpp");
    let id = get_field(unit, "observer").unwrap().as_str().unwrap().to_owned();
    let ids: Vec<_> = get_field(&old, "selected_observers")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    let n = i64::try_from(ids.len()).unwrap();
    let row = object(&[
        ("observer", Value::Str(id)),
        ("state", Value::Str("mismatch".into())),
        ("message", Value::Str("altered g".into())),
        ("findings", Value::Int(1)),
        ("indeterminate", Value::Int(0)),
    ]);
    let mut report = verify_report(&ids, n, n - 1, "not_verified", false, vec![row]);
    copy_verify_report_identity(&old, &mut report);
    *edit_field(&mut report, "round") = Value::Int(2);
    write_json(&path, &report);
    // The stand-in ends its strict round with status 1.
    let script = fs::read_to_string(&fx.slip).unwrap().replace(
        "cmd=verify-strict\n          emit_run_records\n          exit 0",
        "cmd=verify-strict\n          emit_run_records\n          exit 1",
    );
    common::write_executable(&fx.slip, script).unwrap();
    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.closed_world = true;
    let mut out = Vec::new();
    let ran =
        migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &migrate::Record::Curve, &mut out)
            .map(|run| run.passed);
    let out = String::from_utf8_lossy(&out);
    let shown = out.contains("verify_rejected=1") || out.contains("altered g");
    assert!(ran != Ok(true) || shown, "{ran:?}\n{out}");
}

/// Verify finds that `ok_tu.cpp` is stale. `slip verify` writes `agreement`
/// for each declaration with rules, so for each migration.
#[test]
fn zz_a_report_without_agreement_is_refused() {
    let fx = MigrateFixture::new(false);
    let mut report = read_json(&report_path(&fx));
    let unit = get_field(&report, "accepting_observers").unwrap().as_array().unwrap()[0].clone();
    *edit_field(&mut report, "agreement") =
        object(&[("stale", Value::Array(vec![object(&[("observer", unit)])]))]);
    write_json(&report_path(&fx), &report);
    let (ran, out) = run_args(&fx, &[]);
    assert!(out.contains(" verified=0 "), "control: {ran:?}\n{out}");
    drop_field(&mut report, "agreement");
    write_json(&report_path(&fx), &report);
    let (ran, out) = run_args(&fx, &[]);
    assert!(ran.is_err(), "{ran:?}: {}", outcomes(&out));
}

/// The rebuilt report of `--iteration` is refused with the units named.
#[test]
fn zz_iteration_names_the_units_of_a_refused_report() {
    let it = Iteration::planted();
    let shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
    let verdict = shard.verdict.clone().unwrap();
    // Three findings are waived at the site and verify accepted two.
    let bytes =
        accepted_sites::waived_shard(shard, verdict.pre, verdict.rules, &[("d.h:2:3", 3)], 2)
            .to_bytes();
    let store = Store::open(&it.store, Access::Exclusive).unwrap();
    store.publish_shard(&it.plan, Phase::Verify, it.round, &it.observer, &bytes).unwrap();
    drop(store);
    let id = slip_model::formats::content_id(&bytes).unwrap();
    it.record(|r| {
        r.jobs.iter_mut().find(|j| j.observer == it.observer).unwrap().shard = Some(id);
    });
    let (ran, out) = it.run();
    let error = format!("{ran:?}");
    assert!(ran.is_err() && error.contains("clang_rejected_tu.cpp"), "{error}\n{out}");
    let line = out.lines().find(|l| l.contains("report refused, no verdict for ")).expect(&out);
    assert!(line.contains("clang_rejected_tu.cpp"), "{line}");
}

/// Two sites that no finding shares: the sum of the entries is the count.
#[test]
fn zz_disjoint_sites_add_up() {
    let mut report = nomination_report(4, 1);
    let Value::Array(tier) = edit_field(&mut report, "verified_by_outcome") else { unreachable!() };
    *edit_field(&mut tier[0], "waived") = waived(&[
        ("declared_site", "d.h:2:3", 2),
        ("declared_site", "e.h:1:1", 1),
        ("substitution/unaccounted", "deduction", 1),
    ]);
    let unit = summary_unit("a");
    let shard = || {
        let places = [("d.h:2:3".to_owned(), 2), ("e.h:1:1".to_owned(), 1)].into();
        Ok(xtask::corpus::accepted_sites::AcceptedSites { findings: 3, places })
    };
    let graded = migrate::parse_verify_verdicts(
        &report,
        &[&unit],
        TEST_VERIFY_PLAN,
        1,
        TEST_VERIFY_OVERLAY,
        &|_| shard(),
    );
    assert!(
        matches!(graded.as_ref().map(|v| &v["a"]), Ok(VerifyVerdict::AcceptedByOutcome { .. })),
        "{graded:?}"
    );
}

/// A row that waives pattern sites and no finding does not cover for the
/// direct findings of an observer that verify rejects.
#[test]
fn zz_a_pattern_waiver_does_not_cover_a_mismatch() {
    let mut report = nomination_report(3, 0);
    *edit_field(&mut report, "closed_world_effective") = Value::Bool(true);
    *edit_field(&mut report, "strict_patterns") = Value::Bool(false);
    let left = object(&[("observer", Value::Str("a".into())), ("sites", Value::Int(1))]);
    *edit_field(&mut report, "patterns") =
        object(&[("residue_observers", Value::Array(vec![left]))]);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![object(&[
        ("observer", Value::Str("a".into())),
        ("keys", Value::Int(0)),
        ("pattern_sites", Value::Int(1)),
    ])]);
    assert_eq!(grade(&report), None);
}

/// The run's own verdict has to follow from its rows. A report that breaks
/// this gives no grade, so it is refused and not read as one without grades.
#[test]
fn zz_a_run_verdict_against_its_rows_is_refused() {
    let row = |state: &str| {
        object(&[
            ("observer", Value::Str("a".into())),
            ("state", Value::Str(state.into())),
            ("message", Value::Str("m".into())),
            ("findings", Value::Int(1)),
            ("indeterminate", Value::Int(0)),
        ])
    };
    let failed = |verdict: &str, n, rows| {
        let mut report = verify_report(&["a"], 1, n, verdict, false, rows);
        *edit_field(&mut report, "run_wide_failure") = Value::Bool(true);
        report
    };
    let accepted: Vec<_> = [
        ("verified, run-wide failure", failed("verified", 1, vec![])),
        ("incomplete, run-wide failure", failed("incomplete", 1, vec![])),
        (
            "incomplete, a rejection",
            verify_report(&["a"], 1, 0, "incomplete", false, vec![row("mismatch")]),
        ),
        (
            "verified, a rejection",
            verify_report(&["a"], 1, 0, "verified", false, vec![row("mismatch")]),
        ),
    ]
    .into_iter()
    .filter(|(_, report)| parse_fixture_verdicts(report, &[&summary_unit("a")]).is_some())
    .map(|(name, _)| name)
    .collect();
    assert!(accepted.is_empty(), "read: {accepted:?}");
}

/// Each list of a report names a selected unit once, and the counts and the
/// scoped grades agree with the lists. Every row here breaks one of these.
#[test]
fn zz_a_report_that_contradicts_its_lists_is_refused() {
    let failure = |id: &str, state: &str, indeterminate| {
        object(&[
            ("observer", Value::Str(id.into())),
            ("state", Value::Str(state.into())),
            ("message", Value::Str("m".into())),
            ("findings", Value::Int(1)),
            ("indeterminate", Value::Int(indeterminate)),
        ])
    };
    let scoped = |id: &str, verdict: &str, reasons: &[&str]| {
        object(&[
            ("observer", Value::Str(id.into())),
            ("verdict", Value::Str(verdict.into())),
            ("reasons", Value::Array(reasons.iter().map(|r| Value::Str((*r).into())).collect())),
            ("sites", Value::Array(vec![])),
        ])
    };
    let base = |state: &str, indeterminate| {
        let rows = vec![failure("a", state, indeterminate)];
        verify_report(&["a", "b"], 2, 1, "not_verified", false, rows)
    };
    let list = |rows: Vec<Value>| Value::Array(rows);
    let sites =
        |id: &str, n| object(&[("observer", Value::Str(id.into())), ("sites", Value::Int(n))]);
    let with = |name: &str, value: Value| {
        let mut report = base("mismatch", 0);
        *edit_field(&mut report, name) = value;
        report
    };
    let residue = |rows| with("patterns", object(&[("residue_observers", list(rows))]));
    let count = |name: &str, n| {
        let mut report = base("mismatch", 0);
        *edit_field(edit_field(&mut report, "observers"), name) = Value::Int(n);
        report
    };
    let strs = |ids: &[&str]| list(ids.iter().map(|s| Value::Str((*s).into())).collect());
    let mut unearned = base("mismatch", 1);
    *edit_field(&mut unearned, "migration_verdicts") =
        list(vec![scoped("a", "verified_by_outcome", &[]), scoped("b", "verified", &[])]);
    let mut no_reason = base("mismatch", 0);
    *edit_field(&mut no_reason, "migration_verdicts") =
        list(vec![scoped("a", "unverified", &[""]), scoped("b", "verified", &[])]);
    let mut both = count("verified", 2);
    *edit_field(&mut both, "accepting_observers") = strs(&["a", "b"]);
    let read = |report: &Value| {
        parse_fixture_verdicts(report, &[&summary_unit("a"), &summary_unit("b")]).is_some()
    };
    assert!(read(&base("mismatch", 0)) && read(&base("mismatch", 1)), "control");
    let z = object(&[("observer", Value::Str("z".into()))]);
    let accepted: Vec<_> = [
        ("an outcome grade the tier list does not give", unearned),
        ("a unit accepted and rejected", both),
        ("a wrong verified count", count("verified", 2)),
        ("a wrong unchanged count", count("unchanged", 1)),
        ("a wrong selected count", count("selected", 3)),
        ("a unit selected twice", with("selected_observers", strs(&["a", "b", "b"]))),
        ("a selected unit nobody asked for", with("selected_observers", strs(&["a", "b", "z"]))),
        ("an unknown state", {
            let rows = vec![failure("a", "mismatch", 0)];
            let mut report = verify_report(&["a", "b"], 2, 1, "not_verified", false, rows);
            *edit_field(&mut report, "not_verified") = list(vec![failure("a", "new_state", 0)]);
            *edit_field(&mut report, "run_wide_failure") = Value::Bool(true);
            report
        }),
        ("agreement not an object", with("agreement", list(vec![]))),
        ("a stale unit not selected", with("agreement", object(&[("stale", list(vec![z]))]))),
        ("patterns not an object", with("patterns", list(vec![]))),
        ("residue without a site", residue(vec![sites("b", 0)])),
        ("residue listed twice", residue(vec![sites("b", 1), sites("b", 1)])),
        ("an empty reason", no_reason),
    ]
    .into_iter()
    .filter(|(_, report)| read(report))
    .map(|(name, _)| name)
    .collect();
    assert!(accepted.is_empty(), "read: {accepted:?}");
}

/// `--iteration` keeps the scoped grades of the rebuilt report. Without them
/// the harness would grade the units by the plain lists.
#[test]
fn zz_iteration_keeps_the_scoped_grades() {
    let it = Iteration::planted();
    let store = Store::open(&it.store, Access::Shared).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&it.plan).unwrap().unwrap()).unwrap();
    drop(store);
    let summary = read_json(&it.fx.stage.join("summary.json"));
    let overlay =
        Digest::from_hex(get_field(&summary, "overlay").unwrap().as_str().unwrap()).unwrap();
    let report = xtask::corpus::iteration::read_tool_judge_report(
        &it.store,
        &plan,
        it.plan,
        overlay,
        &it.fx.stage.join("declared.decl"),
        it.round,
        &plan.observers.iter().collect::<Vec<_>>(),
    )
    .unwrap();
    let Some(Value::Array(rows)) = get_field(&report, "migration_verdicts") else {
        panic!("the report has no `migration_verdicts`");
    };
    assert_eq!(rows.len(), plan.observers.len());
}
