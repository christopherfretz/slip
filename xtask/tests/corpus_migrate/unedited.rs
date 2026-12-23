//! What verify said of a unit the migration did not edit
//! (`spec/landed/harness/WP-562.md`, `spec/harness.md` §6.6).

use super::*;

const HEADER: &str = "#pragma once\nnamespace legacy { inline int f(int x) { return x + 1; } }\n";

/// A run of the real `slip` over three units: `a.cpp` and `b.cpp` include
/// `h.h`, which the migration edits, and `c.cpp` reads no edited file.
struct Staged {
    passed: bool,
    transcript: String,
    result: Value,
}

impl Staged {
    fn of((run, transcript, result): Ran) -> Self {
        let passed = run.unwrap_or_else(|e| panic!("{e:?}\n{transcript}"));
        Self { passed, transcript, result: result.unwrap() }
    }

    fn outcome(&self, main: &str) -> (&str, Option<&str>) {
        let row = row_named(&self.result, "main", main);
        (get_str(row, "outcome").unwrap(), get_str(row, "cause"))
    }

    /// The build and the link are fine, so `met` and the exit are verify's.
    #[track_caller]
    fn met(&self, met: bool) {
        assert_eq!(get_field(&self.result, "met"), Some(&Value::Bool(met)), "{}", self.transcript);
        let line = self.transcript.lines().rev().find(|l| l.starts_with("target=full ")).unwrap();
        assert!(line.contains(&format!("build=ok link=ok tests=- met={met} ")), "{line}");
        assert_eq!(self.passed, met, "{line}");
    }

    #[track_caller]
    fn total(&self, outcome: &str, n: u64) {
        let totals = get_field(&self.result, "totals").unwrap();
        assert_eq!(get_u64(totals, outcome), Some(n), "{outcome}: {}", self.transcript);
    }
}

fn get_str<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    get_field(value, name).and_then(Value::as_str)
}

/// Runs `corpus target run` with the closed world. `slip migrate run` repairs
/// an image that verify rejects, so the image is written for the first text of
/// `file` and the harness judges it with `late` in its place: what a rejection
/// the tool missed looks like. `slip`, clang and verify are the real ones; the
/// build tools are stand-ins that always succeed.
fn staged(tag: &str, file: &str, late: &str) -> Staged {
    let run = Staged::of(target_run(tag, file, late, false));
    assert!(run.transcript.contains("closed_world=true"), "{}", run.transcript);
    assert!(run.transcript.contains("build=ok link=ok"), "{}", run.transcript);
    run
}

/// What the command returns, its transcript and the target's result file.
type Ran = (Result<bool, Failure>, String, Option<Value>);

fn target_run(tag: &str, file: &str, late: &str, iteration: bool) -> Ran {
    let fx = Fixture::new(tag);
    let root = fx.root.join("corpora");
    let layout = Layout::new(&root, "llvm");
    let (clangxx, clangxx_name) = find_clangxx();
    fx.write("corpora/llvm/src/dep/d.h", "#pragma once\n");
    fx.write("corpora/llvm/src/h.h", HEADER);
    let units = [
        ("a.cpp", "#include \"h.h\"\nnamespace legacy { int fa() { return f(1); } }\n"),
        ("b.cpp", "#include \"h.h\"\nint b() { return 2; }\n"),
        ("c.cpp", "int c() { return 3; }\n"),
    ];
    let mut entries = Vec::new();
    for (name, text) in units {
        fx.write(&format!("corpora/llvm/src/{name}"), text);
        let main = layout.src.join(name).display().to_string();
        let arguments = [&clangxx.display().to_string(), "-std=c++20", "-c", &main]
            .into_iter()
            .map(|a| Value::Str(a.to_owned()))
            .collect();
        entries.push(object(&[
            ("directory", Value::Str(layout.src.display().to_string())),
            ("file", Value::Str(main.clone())),
            ("arguments", Value::Array(arguments)),
        ]));
    }
    fs::create_dir_all(&layout.build).unwrap();
    write_json(&layout.database(), &Value::Array(entries));
    fx.write("kiln/scripts/oss/projects.toml", KILN_ROWS);
    fx.write(
        "bench/corpora.toml",
        &format!(
            "[llvm]\nkiln = \"mini_project\"\ncxx_std = 20\nbuild_type = \"Release\"\n\
             c_compiler = \"{clangxx_name}\"\ncxx_compiler = \"{clangxx_name}\"\n\
             configure = []\ngenerate = [\"gen\"]\n"
        ),
    );
    fx.write(
        "bench/targets.toml",
        "[full]\ncorpus = \"llvm\"\nfrom = \"legacy\"\nto = \"acme\"\nowned = [\"src\"]\n\
         readonly = [\"src/dep\"]\ntier = \"manual\"\nstate = \"planned\"\n",
    );

    fx.write("late.cpp", late);
    let slip = fx.root.join("slip");
    common::write_executable(
        &slip,
        format!(
            "#!/bin/sh\n{} \"$@\"\nr=$?\nif [ \"$1 $2\" = \"migrate run\" ]; then cp {} {}; fi\nexit $r\n",
            ci_support::host_slip_exe().display(),
            fx.root.join("late.cpp").display(),
            layout.src.join(file).display(),
        ),
    )
    .unwrap();
    let reply = fx.root.join("reply");
    let sources = units.iter().map(|(name, _)| (*name).to_owned()).collect();
    write_file_api_reply(&reply, &[("all#", "all3", &[], sources)]);
    let bin = fx.root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for (tool, script) in [
        (
            "cmake",
            format!(
                "#!/bin/sh\nset -eu\nmkdir -p .cmake/api/v1/reply\n\
                 cp {}/* .cmake/api/v1/reply/\nprintf '[]\\n' > compile_commands.json\n",
                reply.display()
            ),
        ),
        ("make", "#!/bin/sh\nexit 0\n".to_owned()),
        ("time", "#!/bin/sh\nshift 3\nexec \"$@\"\n".to_owned()),
    ] {
        common::write_executable(&bin.join(tool), script).unwrap();
    }
    let mut path = OsString::from(&bin);
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap());
    let env = Env {
        corpus_dir: Some(root.into()),
        target_dir: None,
        path: Some(path),
        probe_cache: None,
    };
    let opts = RunOptions {
        target: "full".to_owned(),
        jobs: Some(1),
        slip: Some(slip),
        history_dir: Some(PathBuf::from("curves")),
        iteration,
        ..RunOptions::default()
    };
    let mut out = Vec::new();
    let run = targets::run(&fx.root, &opts, &env, &mut out);
    let transcript = String::from_utf8(out).unwrap();
    let mut result = targets::result_path(&fx.root, "full");
    if iteration {
        result = xtask::corpus::iteration::iteration_result_path(&result);
    }
    let result = result.exists().then(|| read_json(&result));
    (run, transcript, result)
}

/// `b.cpp` is not edited and `h.h` under it is: after the move, its call binds
/// to the moved function.
#[test]
fn a_rejected_unit_with_an_edited_header_is_verify_rejected() {
    let run = staged(
        "unedited-header",
        "b.cpp",
        "#include \"h.h\"\nnamespace acme { int f(long); int b() { return f(1); } }\n",
    );
    assert_eq!(run.outcome("a.cpp"), ("verified", None));
    assert_eq!(run.outcome("b.cpp"), ("verify_rejected", Some("mismatch")));
    assert_eq!(run.outcome("c.cpp"), ("unchanged", None));
    run.total("verify_rejected", 1);
    run.total("unchanged", 1);
    run.total("wrong", 0);
    run.met(false);
}

#[test]
fn a_run_that_verify_accepts_is_met() {
    let run = staged("unedited-accepted", "c.cpp", "int c() { return 3; }\n");
    assert_eq!(run.outcome("c.cpp"), ("unchanged", None));
    run.met(true);
}

/// `c.cpp` reads no edited file and has the name `legacy::f` moves to. The
/// tool took it for unaffected, so its counts are not to be trusted: the run
/// stops, with the unit's row and the totals printed first.
#[test]
fn a_rejected_unit_that_reads_no_edited_file_stops_the_run() {
    let late = "namespace acme { inline int f(int x) { return x * 2; } }\n\
                int c() { return acme::f(1); }\n";
    let (run, transcript, result) = target_run("unedited-taken-name", "c.cpp", late, false);
    let Err(Failure::Error(error)) = run else { panic!("{run:?}\n{transcript}") };
    assert!(error.contains("rejects 1 unit(s) that read no changed file"), "{error}");
    assert!(error.contains("c.cpp: rejected (mismatch; "), "{error}");
    let row = transcript.find("\n  NOT ACCEPTED c.cpp: rejected (mismatch; ");
    let totals = transcript.find(" verified=2 ");
    assert!(row.is_some() && row < totals, "{transcript}");
    assert!(transcript.contains(" verify_rejected=1 "), "{transcript}");
    assert_eq!(transcript.matches("  NOT ACCEPTED ").count(), 1, "{transcript}");
    assert_eq!(result, None, "a stopped run has no result");
}

/// Verify cannot parse `c.cpp`. The closed world needs every unit, so its
/// report withholds the acceptance of the other two.
#[test]
fn an_unparsed_unit_that_reads_no_edited_file_is_indeterminate_by_name() {
    let run = staged("unedited-unparsed", "c.cpp", "int c() { return nothing; }\n");
    assert_eq!(run.outcome("a.cpp"), ("indeterminate", Some("verify_report")));
    assert_eq!(run.outcome("b.cpp"), ("indeterminate", Some("verify_report")));
    let (outcome, cause) = run.outcome("c.cpp");
    assert_eq!(outcome, "indeterminate");
    assert!(cause.unwrap().starts_with("never_parsed:c.cpp:1:"), "{cause:?}");
    run.total("indeterminate", 3);
    run.total("unchanged", 0);
    run.total("unchanged_not_checked", 0);
    run.met(false);
}

/// The same with an edited unit that does not parse: `c.cpp` is the innocent
/// one.
#[test]
fn an_unedited_unit_is_indeterminate_when_verify_withholds_its_acceptance() {
    let late = "#include \"h.h\"\nint b() { return nothing; }\n";
    let run = staged("unedited-withheld", "b.cpp", late);
    assert_eq!(run.outcome("c.cpp"), ("indeterminate", Some("verify_report")));
    run.total("unchanged", 0);
    run.total("unchanged_not_checked", 0);
}

/// The migration's own judge is asked about every unit as well.
#[test]
fn an_iteration_run_counts_an_accepted_unedited_unit_as_unchanged() {
    let run = target_run("unedited-iteration", "c.cpp", "int c() { return 3; }\n", true);
    let run = Staged::of(run);
    assert_eq!(run.outcome("a.cpp"), ("verified", None));
    assert_eq!(run.outcome("c.cpp"), ("unchanged", None));
    run.total("unchanged", 1);
    run.total("unchanged_not_checked", 0);
}

/// One unedited unit is accepted by outcome, one has pending ownership, and
/// verify accepts the others.
#[test]
fn a_run_states_the_unchanged_units_that_verify_could_not_check() {
    let fx = MigrateFixture::with_options(FixtureEdits::ClosedWorldRetry, "corpora", false, None);
    let mut report = read_json(&fx.stage.join("verify-strict-report.json"));
    let summary = read_json(&fx.stage.join("summary.json"));
    let observer =
        |file| get_field(row_named(&summary, "main_path", file), "observer").unwrap().clone();
    let by_outcome = observer("unchanged_tu.cpp");
    let pending = observer("clang_rejected_tu.cpp");
    *edit_field(&mut report, "round") = Value::Int(1);
    *edit_field(&mut report, "strict_patterns") = Value::Bool(false);
    *edit_field(&mut report, "verdict") = Value::Str("not_verified".into());
    *edit_field(&mut report, "run_wide_failure") = Value::Bool(true);
    let counts = edit_field(&mut report, "observers");
    for (state, n) in [("verified", 5), ("mismatch", 1), ("verified_by_outcome", 1)] {
        *edit_field(counts, state) = Value::Int(n);
    }
    let Value::Array(accepting) = edit_field(&mut report, "accepting_observers") else {
        unreachable!()
    };
    accepting.retain(|id| *id != by_outcome);
    *edit_field(&mut report, "not_verified") = Value::Array(vec![object(&[
        ("observer", by_outcome.clone()),
        ("state", Value::Str("mismatch".into())),
        ("message", Value::Str("indeterminate substitution".into())),
        ("findings", Value::Int(2)),
        ("indeterminate", Value::Int(2)),
    ])]);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![object(&[
        ("observer", by_outcome.clone()),
        ("keys", Value::Int(2)),
        ("waived", waived_entries(&[UNACCOUNTED], 2)),
    ])]);
    // Two of its findings are no longer indeterminate, and a cleared pair
    // waives them: not a rejection that stops the run.
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    *edit_field(&mut rows[0], "findings") = Value::Int(4);
    add_pair(&mut report, vec![directive(1, 2, 17)]);
    settle_ownership(&mut report, pending.clone(), 0, 0, 6);
    let units = get_field(&report, "selected_observers").unwrap().as_array().unwrap();
    let scoped = units.iter().map(|id| {
        let (verdict, reasons): (_, &[&str]) = if *id == by_outcome {
            ("verified_by_outcome", &[])
        } else if *id == pending {
            ("unverified", &["ownership"])
        } else {
            ("verified", &[])
        };
        migration_row(id.clone(), verdict, reasons)
    });
    *edit_field(&mut report, "migration_verdicts") = Value::Array(scoped.collect());
    write_json(&fx.stage.join("verify-report.json"), &report);

    let (name, mut opts) = parse_args(&fixture_args(&fx, "1")).unwrap();
    opts.closed_world = true;
    let mut out = Vec::new();
    let record = migrate::Record::Curve;
    migrate::run_recorded(&fx.repo, &name, &opts, &fx.env(), &record, &mut out).unwrap();
    let transcript = String::from_utf8(out).unwrap();
    let result = fixture_result(&fx);
    let cause = |file| {
        let row = row_named(&result, "main", file);
        assert_eq!(get_str(row, "outcome"), Some("unchanged"), "{file}: {transcript}");
        get_str(row, "cause").map(str::to_owned)
    };
    assert_eq!(cause("unchanged_tu.cpp"), None);
    assert_eq!(cause("clang_rejected_tu.cpp").as_deref(), Some("ownership"));
    assert!(
        transcript.contains(" unchanged=4 unchanged_ownership=1 unchanged_not_checked=0 "),
        "{transcript}"
    );
    let rows: Vec<_> = transcript.lines().filter(|l| l.contains("NOT ACCEPTED")).collect();
    assert_eq!(
        rows,
        [
            "NOT ACCEPTED: verify does not accept 1 unit(s) that are not edited:",
            "  NOT ACCEPTED clang_rejected_tu.cpp: not checked (ownership), counted as unchanged",
        ]
    );
}

fn unedited(verify: Option<&VerifyVerdict>) -> UnitEvidence<'_> {
    UnitEvidence {
        edited: false,
        final_map_failed: false,
        frozen: false,
        frozen_map_cause: None,
        round0_status: "ok",
        refusal_reasons: &[],
        clang: None,
        verify,
    }
}

#[test]
fn an_unedited_unit_takes_the_verdict_of_verify() {
    let cause = || "why".to_owned();
    let rejected = VerifyVerdict::Rejected { cause: cause() };
    let by_outcome = VerifyVerdict::AcceptedByOutcome { cause: cause() };
    let indeterminate = VerifyVerdict::Indeterminate { cause: cause() };
    let pending = VerifyVerdict::OwnershipPending;
    let both = VerifyVerdict::UndecidedPending { cause: cause() };
    let accepted = VerifyVerdict::Accepted;
    for (verify, outcome, why) in [
        (Some(&rejected), UnitOutcome::VerifyRejected, Some("why")),
        (Some(&indeterminate), UnitOutcome::Indeterminate, Some("why")),
        (Some(&both), UnitOutcome::Indeterminate, Some("why")),
        (Some(&by_outcome), UnitOutcome::Unchanged, None),
        (Some(&accepted), UnitOutcome::Unchanged, None),
        (Some(&pending), UnitOutcome::Unchanged, Some("ownership")),
        (None, UnitOutcome::UnchangedNotChecked, None),
    ] {
        assert_eq!(classify_unit(&unedited(verify)), (outcome, why.map(str::to_owned)));
    }

    // Only a rejection takes the place of a refusal, a failed map or a freeze.
    let refusal = ["pinned".to_owned()];
    for verify in [None, Some(&accepted), Some(&by_outcome), Some(&indeterminate), Some(&pending)] {
        let refused = UnitEvidence { refusal_reasons: &refusal, ..unedited(verify) };
        assert_eq!(classify_unit(&refused), (UnitOutcome::Refused, Some("pinned".to_owned())));
        let unmapped = UnitEvidence { final_map_failed: true, ..unedited(verify) };
        assert_eq!(classify_unit(&unmapped).0, UnitOutcome::Refused);
        let frozen = UnitEvidence { frozen: true, final_map_failed: true, ..unedited(verify) };
        assert_eq!(classify_unit(&frozen).0, UnitOutcome::Frozen, "{verify:?}");
    }
    let refused = UnitEvidence { refusal_reasons: &refusal, ..unedited(Some(&rejected)) };
    assert_eq!(classify_unit(&refused).0, UnitOutcome::VerifyRejected);
    let frozen = UnitEvidence { frozen: true, ..unedited(Some(&rejected)) };
    assert_eq!(classify_unit(&frozen), (UnitOutcome::Broken, Some("verify:why".to_owned())));

    // An edited unit with pending ownership is not accepted.
    for verify in [&pending, &both] {
        let edited = UnitEvidence {
            edited: true,
            clang: Some(&ClangVerdict::Accepted),
            ..unedited(Some(verify))
        };
        let cause = Some("ownership_pending".to_owned());
        assert_eq!(classify_unit(&edited), (UnitOutcome::VerifyRejected, cause));
    }
}

/// Names `observer` for a skipped group that could hide owned content, in a
/// run whose ownership fold has `conflicts`, `unkeyable` entries and `folded`
/// observers.
pub(super) fn settle_ownership(
    report: &mut Value,
    observer: Value,
    conflicts: i128,
    unkeyable: i128,
    folded: i128,
) {
    let total = |n| object(&[("total", Value::Int(n)), ("listed", Value::Array(Vec::new()))]);
    let row = object(&[("observer", observer)]);
    *edit_field(report, "agreement") = object(&[
        ("stale", Value::Array(Vec::new())),
        ("ownership_pending", Value::Array(vec![row])),
    ]);
    *edit_field(report, "ownership") = object(&[
        ("observers", Value::Int(folded)),
        ("conflicts", total(conflicts)),
        ("unkeyable", total(unkeyable)),
    ]);
}

/// A report on `a` whose own comparison is clean.
fn pending_report(conflicts: i128, unkeyable: i128, folded: i128) -> Value {
    let mut report = verify_report(&["a"], 1, 1, "not_verified", true, Vec::new());
    *edit_field(edit_field(&mut report, "observers"), "mismatch") = Value::Int(0);
    settle_ownership(&mut report, Value::Str("a".into()), conflicts, unkeyable, folded);
    scope(&mut report, &["ownership"]);
    report
}

fn migration_row(observer: Value, verdict: &str, reasons: &[&str]) -> Value {
    object(&[
        ("observer", observer),
        ("verdict", Value::Str(verdict.into())),
        ("sites", Value::Array(Vec::new())),
        ("reasons", Value::Array(reasons.iter().map(|r| Value::Str((*r).into())).collect())),
    ])
}

fn scope(report: &mut Value, reasons: &[&str]) {
    let row = migration_row(Value::Str("a".into()), "unverified", reasons);
    *edit_field(report, "migration_verdicts") = Value::Array(vec![row]);
}

fn verdict_of_a(report: &Value) -> VerifyVerdict {
    let unit = summary_unit("a");
    parse_fixture_verdicts(report, &[&unit]).unwrap().remove("a").unwrap()
}

/// Verify gives a pending group and an ownership conflict the same reason,
/// `ownership`. Only the first leaves the unit's own comparison standing.
#[test]
fn pending_ownership_is_told_apart_from_an_ownership_conflict() {
    let rejected = VerifyVerdict::Rejected { cause: "ownership_pending".to_owned() };
    assert_eq!(verdict_of_a(&pending_report(0, 0, 1)), VerifyVerdict::OwnershipPending);
    assert_eq!(verdict_of_a(&pending_report(1, 0, 1)), rejected, "a conflict");
    assert_eq!(verdict_of_a(&pending_report(0, 1, 1)), rejected, "an unkeyable entry");
    assert_eq!(verdict_of_a(&pending_report(0, 0, 0)), rejected, "an observer not folded");
    let mut report = pending_report(0, 0, 1);
    scope(&mut report, &["ownership", "site_blinded"]);
    assert_eq!(verdict_of_a(&report), rejected, "a second reason");

    // The unit's own comparison is not clean, and all its findings are waived.
    let over = |mut report: Value, pending: &Value| {
        for field in ["agreement", "ownership", "migration_verdicts"] {
            *edit_field(&mut report, field) = get_field(pending, field).unwrap().clone();
        }
        *edit_field(edit_field(&mut report, "observers"), "mismatch") = Value::Int(1);
        report
    };
    let report = over(nomination_report(1, 1), &pending_report(0, 0, 1));
    assert_eq!(verdict_of_a(&report), rejected, "a waived mismatch");

    // Nothing waives them. The row shows no difference when verify could
    // decide none of the findings.
    let mismatch = |findings, indeterminate, pending: &Value| {
        let mut report = nomination_report(findings, indeterminate);
        *edit_field(&mut report, "verified_by_outcome") = Value::Array(Vec::new());
        *edit_field(edit_field(&mut report, "observers"), "verified_by_outcome") = Value::Int(0);
        over(report, pending)
    };
    let settled = |reasons: &[&str]| {
        let mut report = pending_report(0, 0, 1);
        scope(&mut report, reasons);
        report
    };
    let both = settled(&["mismatch", "ownership"]);
    let undecided = VerifyVerdict::UndecidedPending { cause: "mismatch:nomination".to_owned() };
    assert_eq!(verdict_of_a(&mismatch(2, 2, &both)), undecided);
    assert_eq!(verdict_of_a(&mismatch(2, 1, &both)), rejected, "a decided finding");
    let other = settled(&["mismatch", "ownership", "site_blinded"]);
    assert_eq!(verdict_of_a(&mismatch(2, 2, &other)), rejected, "another reason");
    let mut conflict = pending_report(1, 0, 1);
    scope(&mut conflict, &["mismatch", "ownership"]);
    assert_eq!(verdict_of_a(&mismatch(2, 2, &conflict)), rejected, "a conflict beside it");
}

#[test]
fn the_line_counts_the_unchanged_units_that_verify_did_not_accept() {
    let unit = |id: &str, outcome, cause: Option<&str>| UnitResult {
        observer: id.to_owned(),
        main: format!("{id}.c"),
        outcome,
        cause: cause.map(str::to_owned),
    };
    let totals = tally_outcomes(&[
        unit("a", UnitOutcome::Unchanged, None),
        unit("b", UnitOutcome::Unchanged, Some("ownership")),
        unit("c", UnitOutcome::UnchangedNotChecked, None),
    ])
    .unwrap();
    let expected = OutcomeTotals {
        total: 3,
        unchanged: 2,
        unchanged_ownership: 1,
        unchanged_not_checked: 1,
        ..OutcomeTotals::default()
    };
    assert_eq!(totals, expected);

    let point = |totals: &str| {
        let text = format!(
            "{{\"target\":\"t\",\"totals\":{{\"total\":3,\"wrong\":0,\"verified\":0,\
             \"refused\":0,\"verify_rejected\":0,\"clang_rejected\":0,\"indeterminate\":0,{totals}}}}}"
        );
        (targets::line(&json::parse(text.as_bytes()).unwrap(), None), parse_history_jsonl(&text))
    };
    let (line, points) =
        point("\"unchanged\":2,\"unchanged_ownership\":1,\"unchanged_not_checked\":1");
    assert!(line.contains(" unchanged=2 unchanged_ownership=1 unchanged_not_checked=1 "), "{line}");
    assert_eq!(points.unwrap()[0].totals, expected);
    // A point written before the two counts.
    let (line, points) = point("\"unchanged\":3");
    assert!(line.contains(" unchanged=3 indet=0 "), "{line}");
    assert_eq!(points.unwrap()[0].totals.unchanged, 3);
}

/// An edited unit that verify rejects or has no verdict on. The build, the
/// link and the tests are fine in each form of the run.
#[test]
fn a_target_run_with_an_edited_unit_that_verify_does_not_accept_fails() {
    for (unit, outcome) in
        [("verify_rejected_tu.cpp", "verify_rejected"), ("indeterminate_tu.cpp", "indeterminate")]
    {
        let fx = setup_target_fixture(MigrateFixture::new(false));
        set_fixture_moved_above_90(&fx);
        let path = fx.stage.join("verify-report.json");
        let report = read_json(&path);
        let edit = "--- tests_T1.txt\n+++ tests_T1.txt\n@@ -1,2 +1,2 @@\n a passed\n\
                     -b passed\n+b passed\n";
        let env = tests_fixture(&fx, edit, "");
        for (target, no_tests) in
            [("mini-all.child", false), ("mini-tests", false), ("mini-all", true)]
        {
            let opts = RunOptions { no_tests, ..target_options(&fx, target) };
            for accepted in [false, true] {
                write_json(&path, &report);
                let other = ["verify_rejected_tu.cpp", "indeterminate_tu.cpp"];
                verify_accepts(&fx, other.into_iter().filter(|u| accepted || *u != unit));
                let (passed, transcript) = tests_run(&fx, &env, &opts);
                assert_eq!(passed, Ok(accepted), "{target}: {transcript}");
                let result = read_json(&targets::result_path(&fx.repo, target));
                let totals = get_field(&result, "totals").unwrap();
                assert_eq!(get_u64(totals, outcome), Some(u64::from(!accepted)), "{transcript}");
                if no_tests {
                    assert_eq!(get_field(&result, "met"), None);
                    continue;
                }
                assert_eq!(get_field(&result, "met"), Some(&Value::Bool(accepted)));
                let history =
                    fs::read_to_string(fx.repo.join(format!("curves/{target}.jsonl"))).unwrap();
                let last = json::parse(history.lines().last().unwrap().as_bytes()).unwrap();
                assert_eq!(get_field(&last, "met"), Some(&Value::Bool(accepted)));
                let judge = get_field(&last, "judge").unwrap();
                assert_eq!(get_str(judge, "build"), Some("ok"), "{transcript}");
                assert_eq!(get_field(judge, "met"), Some(&Value::Bool(accepted)));
            }
        }
    }
}
