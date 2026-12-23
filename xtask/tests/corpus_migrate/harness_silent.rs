//! A verdict of verify that is lost or not accepted never ends in a silent
//! grade or in `wrong=0` (`spec/landed/harness/WP-562.md`, `spec/harness.md`
//! §6.6). The staged migrations are C++20.

use super::*;
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::overlay::{Obligation, OverlaySpan, SpellingRole};
use slip_model::transform::Ownership;
use slip_model::verdict::{Finding, FindingKind, Verdict, VerdictKind};
use xtask::corpus::accepted_sites::{AcceptedSites, waived_findings};
use xtask::corpus::iteration::{SurveySnapshot, TOOL_JUDGE_PRE_ROUND, tool_judge_verify_round};
use xtask::corpus::target_tests::no_verify_failure;

fn run_args(fx: &MigrateFixture, more: &[&str]) -> (Result<bool, Failure>, String) {
    let mut args = fixture_args(fx, "1");
    args.extend(more.iter().map(|a| (*a).to_owned()));
    let mut out = Vec::new();
    let ran = migrate::run(&fx.repo, &args, &fx.env(), &mut out);
    (ran, String::from_utf8_lossy(&out).into_owned())
}

/// The run stops with an error that has each of `parts`.
#[track_caller]
fn stops(fx: &MigrateFixture, more: &[&str], parts: &[&str]) -> String {
    let (ran, out) = run_args(fx, more);
    let Err(Failure::Error(error)) = ran else { panic!("{ran:?}: {}", outcomes(&out)) };
    for part in parts {
        assert!(error.contains(part), "{part:?} is not in: {error}");
    }
    out
}

/// Gives the fixture's declaration one rule, as each real migration has.
fn with_a_rule(fx: &MigrateFixture) {
    let name = |text: &str| Name::Identifier(text.as_bytes().to_vec());
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: name("acme"),
        disc: None,
        to_parent: Parent::Root,
        to_name: name("legacy"),
    };
    let files = Ownership { owned: vec![b"/w".to_vec()], readonly: vec![], rebuilt: vec![] };
    let declared =
        Declared::new(vec![rule], vec![], vec![], vec![]).unwrap().with_files(Some(files));
    let bytes = declared.to_bytes();
    let (_, id) = Declared::from_bytes_with_id(&bytes).unwrap();
    fs::write(fx.stage.join("declared.decl"), bytes).unwrap();
    let mut report = read_json(&report_path(fx));
    *edit_field(&mut report, "declared") = Value::Str(id.to_string());
    write_json(&report_path(fx), &report);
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
    match rows {
        Some(rows) => *edit_field(&mut tier[0], "waived") = rows,
        None => drop_field(&mut tier[0], "waived"),
    }
    report
}

/// `slip verify` always writes `waived`, and section 49 never has an empty
/// one. A row without a waiver for its findings is not one it wrote.
#[test]
fn a_row_that_waives_nothing_is_refused() {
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
fn a_report_without_the_tier_count_is_refused() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["clang_rejected_tu.cpp"]);
    let (ran, out) = run_args(&fx, &[]);
    assert!(matches!(ran, Ok(false)) && out.contains(" wrong=1 "), "control: {ran:?}\n{out}");
    fs::remove_file(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap();
    let mut report = read_json(&report_path(&fx));
    drop_field(&mut report, "verified_by_outcome");
    drop_field(edit_field(&mut report, "observers"), "verified_by_outcome");
    write_json(&report_path(&fx), &report);
    stops(&fx, &[], &["`observers`: no count `verified_by_outcome`"]);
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
fn a_report_without_the_scoped_grades_is_refused() {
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
    stops(&fx, &[], &["no `migration_verdicts` and the overlay has spelling roles"]);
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
        Self::planted_in(MigrateFixture::new(false))
    }

    fn planted_in(fx: MigrateFixture) -> Self {
        let it = Self::judged(fx, "clang_rejected_tu.cpp");
        let mut shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
        let old = shard.verdict.take().unwrap();
        shard.verdict =
            Some(Verdict { kind: VerdictKind::Verified, total: 0, findings: Vec::new(), ..old });
        for c in &mut shard.counters {
            c.value = 0;
        }
        shard.validate().unwrap();
        it.publish(&shard);
        it
    }

    /// The shards of the tool's own judge, which rejects the unit that Clang
    /// rejects. `main` is the unit the test is about.
    fn judged(fx: MigrateFixture, main: &str) -> Self {
        let round = TOOL_JUDGE_PRE_ROUND + 1;
        install_tool_judge_verify_artifacts(&fx, round, false, false);
        let summary = read_json(&fx.stage.join("summary.json"));
        let id = |v: &Value, field| {
            Digest::from_hex(get_field(v, field).unwrap().as_str().unwrap()).unwrap()
        };
        let plan = id(&summary, "plan");
        let observer = id(row_named(&summary, "main_path", main), "observer");
        let store = fx.stage.join("store");
        Self { fx, store, plan, round, observer }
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

    /// The run stops, and the error and the transcript name the unit.
    #[track_caller]
    fn loses_the_verdict(&self, why: &str) {
        let main = "clang_rejected_tu.cpp";
        let out = stops(&self.fx, &["--iteration"], &["no tool judge verdict for ", main, why]);
        let line = out.lines().find(|l| l.contains("report refused, no verdict for ")).expect(&out);
        assert!(line.contains(main), "{line}");
    }

    fn map_path(&self) -> PathBuf {
        self.store
            .join("shards")
            .join(self.plan.to_string())
            .join(format!("map.{TOOL_JUDGE_PRE_ROUND}"))
            .join(format!("{}.shard", self.observer))
    }

    /// Stores `shard` as the unit's verify shard and names it in the record.
    fn publish(&self, shard: &slip_model::Shard) {
        let bytes = shard.to_bytes();
        fs::write(self.shard_path(), &bytes).unwrap();
        let id = slip_model::formats::content_id(&bytes).unwrap();
        self.record(|r| {
            r.jobs.iter_mut().find(|j| j.observer == self.observer).unwrap().shard = Some(id);
        });
    }
}

#[test]
fn iteration_control_sees_the_wrong_unit() {
    let it = Iteration::planted();
    let (ran, out) = it.run();
    assert!(matches!(ran, Ok(false)) && out.contains(" wrong=1 "), "{ran:?}\n{out}");
}

/// The run record names a shard and the store has only half of it.
#[test]
fn iteration_refuses_a_cut_verify_shard() {
    let it = Iteration::planted();
    let bytes = it.shard();
    fs::write(it.shard_path(), &bytes[..bytes.len() / 2]).unwrap();
    it.loses_the_verdict("its verify shard is invalid");
}

#[test]
fn iteration_refuses_a_missing_verify_shard() {
    let it = Iteration::planted();
    fs::remove_file(it.shard_path()).unwrap();
    it.loses_the_verdict("its verify shard is not in the store");
}

/// The shard of another run at the same address.
#[test]
fn iteration_refuses_a_stale_verify_shard() {
    let it = Iteration::planted();
    let mut shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
    shard.outcome.warnings = 1;
    fs::write(it.shard_path(), shard.to_bytes()).unwrap();
    it.loses_the_verdict("its verify shard is not the one the run record names");
}

/// The audit requires the jobs of its run record to cover the selection.
#[test]
fn iteration_refuses_a_run_record_without_the_unit() {
    let it = Iteration::planted();
    it.record(|r| r.jobs.retain(|j| j.observer != it.observer));
    it.loses_the_verdict("the verify run record has no job of it");
}

/// The pre-image map shard the verdict was made against is cut short, lost
/// or another one.
#[test]
fn iteration_refuses_a_lost_map_shard() {
    let it = Iteration::planted();
    let bytes = fs::read(it.map_path()).unwrap();
    fs::write(it.map_path(), &bytes[..bytes.len() / 2]).unwrap();
    it.loses_the_verdict("its pre-image map shard is invalid");
    let mut other = slip_model::Shard::from_bytes(&bytes).unwrap();
    other.outcome.warnings = 1;
    fs::write(it.map_path(), other.to_bytes()).unwrap();
    it.loses_the_verdict("its pre-image map shard is not the one its verdict names");
    fs::remove_file(it.map_path()).unwrap();
    it.loses_the_verdict("its pre-image map shard is not in the store");
}

/// The verify shard names an ownership list that the store lacks or has only
/// in part.
#[test]
fn iteration_refuses_a_lost_ownership_list() {
    let fx = MigrateFixture::new(false);
    with_a_rule(&fx);
    let it = Iteration::planted_in(fx);
    let mut shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
    shard.ownership = Some(vec![content_digest(b"no such list")]);
    it.publish(&shard);
    it.loses_the_verdict("is not in the store");
    let store = Store::open(&it.store, Access::Exclusive).unwrap();
    let cut = store.publish_blob(b"not a list").unwrap();
    drop(store);
    shard.ownership = Some(vec![cut]);
    it.publish(&shard);
    it.loses_the_verdict("is invalid");
}

/// Only a job that ended without a shard has no verdict to lose. Its unit is
/// `failed`, as in `slip verify`.
#[test]
fn iteration_grades_a_job_without_a_shard_failed() {
    let it = Iteration::planted();
    it.record(|r| {
        r.jobs.iter_mut().find(|j| j.observer == it.observer).unwrap().shard = None;
    });
    let (ran, out) = it.run();
    assert!(ran.is_ok() && out.contains(" clang_rejected=1 "), "{ran:?}\n{out}");
}

/// A checked publication without its round falls back to an earlier pass.
#[test]
fn iteration_refuses_a_checked_publication_without_its_round() {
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
    let error = "the migration summary's `publication` has no count `verify_round`";
    stops(&it.fx, &["--iteration"], &[error]);
}

/// The driver always writes these members. The grades of an earlier pass are
/// not used in the place of a record that lacks one.
#[test]
fn a_judge_record_without_a_member_is_refused() {
    let overlay = "aa";
    let pass = || {
        object(&[
            ("verify_round", Value::Int(7)),
            ("overlay", Value::Str(overlay.into())),
            ("preview", Value::Bool(false)),
        ])
    };
    let gate = || object(&[("checked", Value::Bool(true)), ("verify_round", Value::Int(9))]);
    let round = |gate: Option<Value>, passes: Value| {
        let mut last = object(&[("judge_passes", passes)]);
        if let Some(gate) = gate {
            *edit_field(&mut last, "publication") = gate;
        }
        tool_judge_verify_round(&Value::Array(vec![last]), overlay)
    };
    let earlier = || Value::Array(vec![pass()]);
    assert_eq!(round(Some(gate()), earlier()), Ok(Some(9)));
    assert_eq!(round(None, earlier()), Ok(Some(7)));
    let without = |mut record: Value, name: &str| {
        drop_field(&mut record, name);
        record
    };
    for (got, why) in [
        (round(Some(without(gate(), "verify_round")), earlier()), "count `verify_round`"),
        (round(Some(without(gate(), "checked")), earlier()), "boolean `checked`"),
        (round(Some(Value::Null), earlier()), "boolean `checked`"),
        (round(None, Value::Null), "list of passes"),
        (round(None, Value::Array(vec![pass(), without(pass(), "preview")])), "`preview`"),
        (round(None, Value::Array(vec![pass(), without(pass(), "overlay")])), "`overlay`"),
        (
            round(None, Value::Array(vec![pass(), without(pass(), "verify_round")])),
            "`verify_round`",
        ),
    ] {
        let error = got.unwrap_err();
        assert!(error.contains(why), "{why:?} is not in: {error}");
    }
}

/// A run that judges no unit at all.
#[test]
fn a_run_of_zero_units_is_not_wrong_0() {
    let fx = MigrateFixture::new(true);
    let path = fx.stage.join("summary.json");
    let mut summary = read_json(&path);
    *edit_field(&mut summary, "units") = Value::Array(vec![]);
    *edit_field(&mut summary, "overlay") = Value::Null;
    write_json(&path, &summary);
    stops(&fx, &["--only", "no-such-file"], &["the run selects no unit, so it proves nothing"]);
}

/// What the report has beside the mismatch.
#[derive(Clone, Copy, PartialEq)]
enum Beside {
    Nothing,
    /// The unit and the unedited `clang_rejected_tu.cpp` have a skipped group.
    Pending,
    /// The unit has residue, and the mismatch is its independent verdict.
    Residue,
}

/// A closed-world run in which verify gives the unedited `unchanged_tu.cpp` a
/// mismatch of two findings, `indeterminate` of them undecided.
fn unedited_mismatch(indeterminate: i128, beside: Beside) -> (Result<Value, Failure>, String) {
    let fx = MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    let path = fx.stage.join("verify-strict-report.json");
    let old = read_json(&path);
    let summary = read_json(&fx.stage.join("summary.json"));
    let unit = row_named(&summary, "main_path", "unchanged_tu.cpp");
    let id = get_field(unit, "observer").unwrap().clone();
    let selected = get_field(&old, "selected_observers").unwrap().as_array().unwrap();
    let ids: Vec<_> = selected.iter().map(|v| v.as_str().unwrap()).collect();
    let n = i64::try_from(ids.len()).unwrap();
    let mut row = object(&[
        ("observer", id.clone()),
        ("state", Value::Str("mismatch".into())),
        ("message", Value::Str("altered g".into())),
        ("findings", Value::Int(2)),
        ("indeterminate", Value::Int(indeterminate)),
    ]);
    if beside == Beside::Residue {
        let own = object(&[
            ("state", Value::Str("mismatch".into())),
            ("message", Value::Str("altered g".into())),
        ]);
        *edit_field(&mut row, "independent") = own;
        *edit_field(&mut row, "state") = Value::Str("unverifiable".into());
        *edit_field(&mut row, "message") = Value::Str("residue".into());
    }
    let mut report = verify_report(&ids, n, n - 1, "not_verified", false, vec![row]);
    copy_verify_report_identity(&old, &mut report);
    *edit_field(&mut report, "round") = Value::Int(2);
    if beside == Beside::Pending {
        let other = row_named(&summary, "main_path", "clang_rejected_tu.cpp");
        let other = object(&[("observer", get_field(other, "observer").unwrap().clone())]);
        unedited::settle_ownership(&mut report, id, 0, 0, i128::from(n));
        let agreement = edit_field(&mut report, "agreement");
        let Value::Array(rows) = edit_field(agreement, "ownership_pending") else { unreachable!() };
        rows.push(other);
    }
    write_json(&path, &report);
    // The stand-in ends its strict round with status 1.
    let script = fs::read_to_string(&fx.slip).unwrap();
    let ends = "cmd=verify-strict\n          emit_run_records\n          exit 0";
    assert!(script.contains(ends));
    let script = script.replace(ends, &ends.replace("exit 0", "exit 1"));
    common::write_executable(&fx.slip, script).unwrap();
    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.closed_world = true;
    let mut out = Vec::new();
    let record = migrate::Record::Curve;
    let ran = migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &record, &mut out)
        .map(|run| run.point);
    (ran, String::from_utf8(out).unwrap())
}

/// Verify grades every unit of a closed-world plan. A unit that reads no
/// changed file cannot differ, so a finding there says that the affected set
/// or verify is wrong.
#[test]
fn a_rejected_unit_outside_the_edited_set_stops_the_run() {
    for (indeterminate, beside, outcome) in [
        (0, Beside::Nothing, "verify_rejected"),
        (1, Beside::Nothing, "verify_rejected"),
        (1, Beside::Pending, "verify_rejected"),
        (1, Beside::Residue, "unverified"),
    ] {
        let grade = if beside == Beside::Residue { "unverified" } else { "rejected" };
        let (ran, out) = unedited_mismatch(indeterminate, beside);
        let Err(Failure::Error(error)) = ran else { panic!("{ran:?}\n{out}") };
        assert!(error.contains("verify rejects 1 unit(s) that read no changed file"), "{error}");
        let row = format!(
            "unchanged_tu.cpp: {grade} (altered g; 2 finding(s), {indeterminate} indeterminate), \
             counted as {outcome}"
        );
        assert!(error.contains(&row), "{error}");
        let first = "that are not edited:\n  NOT ACCEPTED ";
        assert!(out.contains(&format!("{first}{row}\n")), "not the first row: {out}");
        let rows = 1 + usize::from(beside == Beside::Pending);
        assert_eq!(out.matches("\n  NOT ACCEPTED ").count(), rows, "{out}");
        assert!(out.contains(&format!(" {outcome}=1 ")), "{out}");
    }
}

/// An indeterminate finding says that verify could not decide, not that the
/// image is wrong. The unit is printed and counted, and the target is not met.
#[test]
fn an_undecided_unit_outside_the_edited_set_is_counted_and_does_not_stop_the_run() {
    for beside in [Beside::Nothing, Beside::Pending] {
        let (ran, out) = unedited_mismatch(2, beside);
        let point = ran.unwrap_or_else(|e| panic!("{e:?}\n{out}"));
        let row = "  NOT ACCEPTED unchanged_tu.cpp: undecided (mismatch:altered g), counted as \
                   indeterminate";
        assert!(out.lines().any(|line| line == row), "{out}");
        assert!(out.contains(" indeterminate=1 ") && out.contains(" verify_rejected=0 "), "{out}");
        assert!(!no_verify_failure(&point), "the run is met");
    }
}

/// The tool's own judge rejects a unit that is not edited.
#[test]
fn iteration_stops_on_a_rejected_unit_outside_the_edited_set() {
    let it = Iteration::judged(MigrateFixture::new(false), "unchanged_tu.cpp");
    let mut shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
    let old = shard.verdict.take().unwrap();
    let finding = Finding {
        kind: FindingKind::Changed,
        key: Some(content_digest(b"changed")),
        file: shard.inputs.as_ref().unwrap()[0].path.clone(),
        pre: Some(content_digest(b"pre")),
        post: Some(content_digest(b"post")),
        name: "g".to_owned(),
        location: None,
    };
    let findings = vec![finding];
    shard.verdict = Some(Verdict { kind: VerdictKind::Mismatch, total: 1, findings, ..old });
    for c in &mut shard.counters {
        c.value = u64::from(["verify.findings", "verify.findings.changed"].contains(&&*c.name));
    }
    shard.validate().unwrap();
    it.publish(&shard);
    let out = stops(
        &it.fx,
        &["--iteration"],
        &["rejects 1 unit(s) that read no changed file", "unchanged_tu.cpp: rejected ("],
    );
    assert!(out.contains("\n  NOT ACCEPTED unchanged_tu.cpp: rejected ("), "{out}");
}

/// Verify finds that `ok_tu.cpp` is stale. `slip verify` writes `agreement`
/// for each declaration with rules, so for each migration.
#[test]
fn a_report_without_agreement_is_refused() {
    let fx = MigrateFixture::new(false);
    with_a_rule(&fx);
    let mut report = read_json(&report_path(&fx));
    let unit = get_field(&report, "accepting_observers").unwrap().as_array().unwrap()[0].clone();
    *edit_field(&mut report, "agreement") =
        object(&[("stale", Value::Array(vec![object(&[("observer", unit)])]))]);
    write_json(&report_path(&fx), &report);
    let (ran, out) = run_args(&fx, &[]);
    assert!(out.contains(" verified=0 "), "control: {ran:?}\n{out}");
    drop_field(edit_field(&mut report, "agreement"), "stale");
    write_json(&report_path(&fx), &report);
    stops(&fx, &[], &["`agreement`: no array `stale`"]);
    drop_field(&mut report, "agreement");
    write_json(&report_path(&fx), &report);
    stops(&fx, &[], &["no `agreement` and the declaration has rules"]);
}

/// The rebuilt report of `--iteration` is refused with the units named.
#[test]
fn iteration_names_the_units_of_a_refused_report() {
    let it = Iteration::planted();
    let shard = slip_model::Shard::from_bytes(&it.shard()).unwrap();
    let verdict = shard.verdict.clone().unwrap();
    // Three findings are waived at the site and verify accepted two.
    let sites = [("d.h:2:3", 3)];
    it.publish(&accepted_sites::waived_shard(shard, verdict.pre, verdict.rules, &sites, 2));
    let (ran, out) = it.run();
    let error = format!("{ran:?}");
    assert!(ran.is_err() && error.contains("clang_rejected_tu.cpp"), "{error}\n{out}");
    let line = out.lines().find(|l| l.contains("report refused, no verdict for ")).expect(&out);
    assert!(line.contains("clang_rejected_tu.cpp"), "{line}");
}

/// Two sites that no finding shares: the sum of the entries is the count.
#[test]
fn disjoint_sites_add_up() {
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
        Ok(AcceptedSites { findings: 3, places })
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
fn a_pattern_waiver_does_not_cover_a_mismatch() {
    let mut report = nomination_report(3, 0);
    *edit_field(&mut report, "closed_world_effective") = Value::Bool(true);
    *edit_field(&mut report, "strict_patterns") = Value::Bool(false);
    let left = object(&[("observer", Value::Str("a".into())), ("sites", Value::Int(1))]);
    *edit_field(&mut report, "patterns") =
        object(&[("residue_observers", Value::Array(vec![left]))]);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![object(&[
        ("observer", Value::Str("a".into())),
        ("keys", Value::Int(0)),
        ("waived", Value::Array(vec![])),
        ("pattern_sites", Value::Int(1)),
    ])]);
    assert_eq!(grade(&report), None);
}

/// The run's own verdict has to follow from its rows. A report that breaks
/// this gives no grade, so it is refused and not read as one without grades.
#[test]
fn a_run_verdict_against_its_rows_is_refused() {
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
fn a_report_that_contradicts_its_lists_is_refused() {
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
        (
            "a stale unit not selected",
            with("agreement", object(&[("stale", list(vec![z.clone()]))])),
        ),
        ("a pending unit not selected", {
            let rows = [("stale", list(vec![])), ("ownership_pending", list(vec![z]))];
            with("agreement", object(&rows))
        }),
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
fn iteration_keeps_the_scoped_grades() {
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

/// A row without a declared site needs nothing from the shard.
#[test]
fn a_row_without_a_declared_site_reads_no_shard() {
    let mut report = nomination_report(3, 3);
    let Value::Array(tier) = edit_field(&mut report, "verified_by_outcome") else { unreachable!() };
    let shard = || -> Result<AcceptedSites, String> { panic!("the shard is read") };
    assert_eq!(waived_findings(&tier[0], shard), Ok(0));
}

/// Each member of the migration summary that steers verify is there, or the
/// run stops with its name. The driver writes the certificate counts with the
/// other members of a judged round.
#[test]
fn a_summary_without_a_member_that_steers_verify_is_refused() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("summary.json");
    let whole = read_json(&path);
    let judged = [("m4.rq.cert.plan", 0), ("m4.rq.cert.post", 0)];
    let edited = |edit: &dyn Fn(&mut Value, usize)| {
        let mut summary = whole.clone();
        let Value::Array(rounds) = edit_field(&mut summary, "rounds") else { unreachable!() };
        let n = rounds.len();
        for (i, round) in rounds.iter_mut().enumerate() {
            edit(round, n - i);
        }
        summary
    };
    let with = |counts: &[(&str, i128)], passes: bool| {
        edited(&|round, left| {
            if left != 1 {
                return;
            }
            for &(name, n) in counts {
                *edit_field(round, name) = Value::Int(n);
            }
            if passes {
                *edit_field(round, "judge_passes") = Value::Array(vec![]);
            }
        })
    };
    let mut frozen = whole.clone();
    drop_field(&mut frozen, "frozen_observers");
    for (summary, member) in [
        (frozen, "`frozen_observers`"),
        (edited(&|round, _| drop_field(round, "s8_units")), "`s8_units`"),
        (with(&judged[..1], false), "`m4.rq.cert.post`"),
        (with(&judged[1..], false), "`m4.rq.cert.plan`"),
        (with(&[], true), "`m4.rq.cert.plan`"),
    ] {
        write_json(&path, &summary);
        stops(&fx, &[], &["migration summary", member]);
    }
    write_json(&path, &with(&judged, true));
    let (ran, out) = run_args(&fx, &[]);
    assert!(ran.is_ok(), "{ran:?}\n{out}");
}

/// The reuse counts of a store that cannot be listed are not printed.
#[test]
fn a_survey_store_that_cannot_be_listed_is_refused() {
    let dir = MigrateFixture::new(true);
    let store = dir.stage.join("survey");
    fs::create_dir(&store).unwrap();
    SurveySnapshot::capture(&store).unwrap();
    for list in ["runs", "shards"] {
        let path = store.join(list);
        fs::write(&path, "").unwrap();
        let error = SurveySnapshot::capture(&store).unwrap_err();
        assert!(error.contains(&format!("cannot list {}", path.display())), "{error}");
        fs::remove_file(&path).unwrap();
    }
    let empty = SurveySnapshot::capture(&store).unwrap();
    fs::create_dir(store.join("runs")).unwrap();
    fs::write(store.join("runs").join(TEST_VERIFY_PLAN.to_string()), "").unwrap();
    let error = empty.measure(&store, TEST_VERIFY_PLAN, &[].into()).unwrap_err();
    assert!(error.contains("cannot list "), "{error}");
}

/// A point that lost a total shows that, and never `wrong=0`.
#[test]
fn a_lost_total_is_not_printed_as_0() {
    let point = |text: &str| targets::line(&json::parse(text.as_bytes()).unwrap(), None) + " ";
    for lost in ["{}", r#"{"totals":{}}"#, r#"{"totals":{},"tests":{"wrong":0}}"#] {
        let line = point(lost);
        for total in ["units", "verified", "indet", "verify_rejected", "broken", "wrong"] {
            assert!(line.contains(&format!(" {total}=- ")), "{total}: {line}");
        }
    }
    let line = point(r#"{"totals":{"wrong":1},"tests":{"wrong":2}}"#);
    assert!(line.contains(" wrong=3 "), "{line}");
}

/// The judge's verdict cannot be added to the target's result file. The run
/// does not end as if it had been.
#[test]
fn a_lost_target_result_fails_the_tests_run() {
    let fx = target_fixture();
    let env = tests_fixture(&fx, TESTS_PATCH, "");
    let result = targets::result_path(&fx.repo, "mini-tests");
    let make = fx.stage.join("tests-bin/make");
    let script = fs::read_to_string(&make).unwrap();
    let lose =
        format!("#!/bin/sh\ncase \"$PWD\" in */migrated/*) rm -f {} ;; esac\n", result.display());
    common::write_executable(&make, script.replacen("#!/bin/sh\n", &lose, 1)).unwrap();
    let (ran, out) = tests_run(&fx, &env, &target_options(&fx, "mini-tests"));
    let Err(Failure::Error(error)) = ran else { panic!("{ran:?}\n{out}") };
    assert!(error.contains("mini-tests.json"), "{error}");
    assert!(out.lines().any(|line| line.starts_with("target=mini-tests ")), "{out}");
}
