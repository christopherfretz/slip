//! A report row that Rule S waives, and reports that cannot be classified
//! (`spec/landed/harness/WP-562.md`, `spec/harness.md` §6.6).

use super::*;
use slip_model::overlay::{Obligation, OverlaySpan, SpellingRole};
use slip_model::verdict::{
    ByOutcome, ClearedNomination, DirectiveSite, Finding, FindingKind, Verdict, VerdictKind,
    Waived, WaivedTemplate,
};
use xtask::corpus::accepted_sites::{AcceptedSites, DECLARED_SITE, VerifyShards};
use xtask::corpus::iteration::TOOL_JUDGE_PRE_ROUND;

fn accepted(findings: u64, places: &[(&str, u64)]) -> AcceptedSites {
    let places = places.iter().map(|&(site, n)| (site.to_owned(), n)).collect();
    AcceptedSites { findings, places }
}

/// Edits the one row of the report's list `list`.
fn edit_row(report: &mut Value, list: &str, field: &str, value: Value) {
    let Value::Array(rows) = edit_field(report, list) else { unreachable!() };
    *edit_field(&mut rows[0], field) = value;
}

fn waived_row(cause: &str, kind: &str, keys: i128) -> Value {
    object(&[
        ("cause", Value::Str(cause.into())),
        ("kind", Value::Str(kind.into())),
        ("keys", Value::Int(keys)),
    ])
}

fn declare(report: &mut Value, sites: &[(&str, i128)]) {
    let mut rows: Vec<_> =
        sites.iter().map(|&(site, keys)| waived_row(DECLARED_SITE, site, keys)).collect();
    let Value::Array(tier) = edit_field(report, "verified_by_outcome") else { unreachable!() };
    if get_field(&tier[0], "nominations").is_some() {
        rows.push(waived_row(CLEARED.0, CLEARED.1, 2));
    }
    rows.push(waived_row(UNACCOUNTED.0, UNACCOUNTED.1, 1));
    edit_row(report, "verified_by_outcome", "waived", Value::Array(rows));
}

/// A row with `indeterminate` 1 and the given declared sites.
fn site_report(findings: i128, sites: &[(&str, i128)]) -> Value {
    let mut report = nomination_report(findings, 1);
    declare(&mut report, sites);
    report
}

fn grade(report: &Value, shard: &Result<AcceptedSites, String>) -> Result<VerifyVerdict, String> {
    let unit = summary_unit("a");
    migrate::parse_verify_verdicts(
        report,
        &[&unit],
        TEST_VERIFY_PLAN,
        1,
        TEST_VERIFY_OVERLAY,
        &|observer| {
            assert_eq!(observer, "a");
            shard.clone()
        },
    )
    .map(|mut verdicts| verdicts.remove("a").unwrap())
}

fn tier() -> VerifyVerdict {
    VerifyVerdict::AcceptedByOutcome { cause: "mismatch:nomination".into() }
}

/// The `migration_verdicts` of a report that accepts `a` by outcome.
fn scoped_tier() -> Value {
    Value::Array(vec![object(&[
        ("observer", Value::Str("a".into())),
        ("verdict", Value::Str("verified_by_outcome".into())),
        ("sites", Value::Array(vec![])),
        ("reasons", Value::Array(vec![])),
    ])])
}

/// The report is refused with the unit named and `why` in the message.
#[track_caller]
fn refused(report: &Value, shard: &Result<AcceptedSites, String>, why: &str) {
    let error = grade(report, shard).unwrap_err();
    assert!(error.contains("inconsistent observer outcomes: "), "{error}");
    assert!(error.contains("a.cpp (a)"), "the unit is not named: {error}");
    assert!(error.contains(why), "{why:?} is not in: {error}");
}

const SITE: &str = "d.h:2:3";

#[test]
fn wp562_a_declared_site_waiver_is_classified_alone_and_beside_a_pair() {
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    let alone = site_report(3, &[(SITE, 2)]);
    let mut mixed = nomination_report(5, 1);
    add_pair(&mut mixed, vec![directive(1, 2, 3)]);
    declare(&mut mixed, &[(SITE, 2)]);
    for mut report in [alone, mixed] {
        assert_eq!(grade(&report, &shard).unwrap(), tier());
        *edit_field(&mut report, "migration_verdicts") = scoped_tier();
        assert_eq!(grade(&report, &shard).unwrap(), tier());
    }
}

/// A key that holds two sites is waived at each and accepted once.
#[test]
fn wp562_a_finding_with_two_sites_counts_once() {
    let sites = [(SITE, 2), ("e.h:1:1", 1)];
    let shard = Ok(accepted(2, &[(SITE, 2), ("e.h:1:1", 1)]));
    assert_eq!(grade(&site_report(3, &sites), &shard).unwrap(), tier());
    // The sum of the rows is not the number of findings they cover.
    refused(&site_report(4, &sites), &shard, "4 finding(s) are not the sum");
}

#[test]
fn wp562_the_waived_count_has_to_be_the_accepted_one() {
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    // The row is off by one against the shard.
    refused(&site_report(3, &[(SITE, 1)]), &shard, "waives 1 finding(s) and verify accepted 2");
    refused(&site_report(3, &[(SITE, 3)]), &shard, "waives 3 finding(s) and verify accepted 2");
    // The row and the shard agree and the findings are off by one.
    refused(&site_report(2, &[(SITE, 2)]), &shard, "2 finding(s) are not the sum");
    refused(&site_report(4, &[(SITE, 2)]), &shard, "4 finding(s) are not the sum");
    // The shard's own counter is off by one.
    let report = site_report(3, &[(SITE, 2)]);
    for findings in [0, 1, 3] {
        refused(&report, &Ok(accepted(findings, &[(SITE, 2)])), "verify.sites.accepted is");
    }
    refused(&site_report(1, &[(SITE, 0)]), &Ok(accepted(0, &[(SITE, 0)])), "waive 0 finding(s)");
}

#[test]
fn wp562_the_waived_sites_have_to_be_the_accepted_ones() {
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    refused(
        &site_report(3, &[("d.h:9:9", 2)]),
        &shard,
        "accepted nothing at the declared site d.h:9:9",
    );
    refused(
        &site_report(3, &[(SITE, 2)]),
        &Ok(accepted(2, &[(SITE, 2), ("e.h:1:1", 1)])),
        "e.h:1:1 is not in `waived`",
    );
    refused(&site_report(3, &[(SITE, 2), (SITE, 2)]), &shard, "is waived twice");
    refused(&site_report(3, &[(SITE, 2)]), &Err("no such shard".into()), "no such shard");
}

/// A direct finding that no waiver covers is never accepted.
#[test]
fn wp562_a_direct_finding_beside_the_waived_ones_is_not_accepted() {
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    // `slip verify` does not list such an observer in the tier: rejected.
    let mut report = nomination_report(4, 1);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![]);
    *edit_field(edit_field(&mut report, "observers"), "verified_by_outcome") = Value::Int(0);
    let cause = "mismatch:nomination".to_owned();
    assert_eq!(grade(&report, &shard).unwrap(), VerifyVerdict::Rejected { cause });
    // A report that lists it is refused, with and without a waiver.
    refused(&site_report(4, &[(SITE, 2)]), &shard, "4 finding(s) are not the sum");
    refused(&nomination_report(3, 1), &shard, "0 accepted at declared sites");
    let mut report = site_report(4, &[(SITE, 2)]);
    edit_row(&mut report, "verified_by_outcome", "keys", Value::Int(3));
    refused(&report, &shard, "it waives 3 of 4 finding(s)");
}

#[test]
fn wp562_a_declared_site_does_not_cover_for_a_pair() {
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    let make = |sites| {
        let mut report = nomination_report(5, 1);
        add_pair(&mut report, sites);
        declare(&mut report, &[(SITE, 2)]);
        report
    };
    let mut witnessed = directive(1, 2, 3);
    *edit_field(&mut witnessed, "witnesses") = Value::Int(1);
    refused(&make(vec![witnessed]), &shard, "has 1 witness(es)");
    refused(&make(vec![]), &shard, "nomination pairs have 0 key(s)");
    // An empty list is not a waiver, even when every count agrees with it.
    let mut report = make(vec![]);
    for (field, n) in [("findings", 3), ("nominations", 0), ("nominations_clear", 0)] {
        edit_row(&mut report, "not_verified", field, Value::Int(n));
    }
    edit_row(&mut report, "verified_by_outcome", "keys", Value::Int(3));
    refused(&report, &shard, "nomination pairs have 0 key(s)");
    for (field, n) in [("nominations_clear", 1), ("nominations", 4)] {
        let mut report = make(vec![directive(1, 2, 3)]);
        edit_row(&mut report, "not_verified", field, Value::Int(n));
        refused(&report, &shard, "nomination pairs have 2 key(s)");
    }
}

#[test]
fn wp562_a_malformed_waiver_is_refused() {
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    let site = || waived_row(DECLARED_SITE, SITE, 2);
    let without = |key: &str| {
        let Value::Object(fields) = site() else { unreachable!() };
        Value::Object(fields.into_iter().filter(|(k, _)| k != key).collect())
    };
    for (waived, why) in [
        (Value::Null, "`waived` is not an array"),
        (site(), "`waived` is not an array"),
        (Value::Array(vec![Value::Int(2)]), "no text `cause`"),
        (Value::Array(vec![without("cause")]), "no text `cause`"),
        (Value::Array(vec![without("kind")]), "no text `kind`"),
        (Value::Array(vec![without("keys")]), "no count `keys`"),
    ] {
        let mut report = site_report(3, &[]);
        edit_row(&mut report, "verified_by_outcome", "waived", waived);
        refused(&report, &shard, why);
    }
}

/// A waiver of pattern sites alone covers no finding, so it cannot have an
/// accepted declared site.
#[test]
fn wp562_a_pattern_waiver_has_no_declared_site() {
    let mut report = verify_report(&["a"], 1, 1, "not_verified", false, vec![]);
    *edit_field(&mut report, "closed_world_effective") = Value::Bool(true);
    *edit_field(&mut report, "strict_patterns") = Value::Bool(false);
    let row = |keys| {
        object(&[("observer", Value::Str("a".into())), ("sites", Value::Int(1)), ("keys", keys)])
    };
    *edit_field(&mut report, "patterns") =
        object(&[("residue_observers", Value::Array(vec![row(Value::Int(0))]))]);
    *edit_field(edit_field(&mut report, "observers"), "verified_by_outcome") = Value::Int(1);
    *edit_field(&mut report, "verified_by_outcome") = Value::Array(vec![row(Value::Int(0))]);
    edit_row(&mut report, "verified_by_outcome", "pattern_sites", Value::Int(1));
    edit_row(&mut report, "verified_by_outcome", "waived", Value::Array(vec![]));
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    let cause = "pattern_unwitnessed".to_owned();
    assert_eq!(grade(&report, &shard).unwrap(), VerifyVerdict::AcceptedByOutcome { cause });
    declare(&mut report, &[(SITE, 2)]);
    refused(&report, &shard, "pattern sites alone has other evidence");
}

/// No row is left out or given a default: the error has the list, the row
/// and the unit.
#[test]
fn wp562_a_row_that_cannot_be_read_names_the_unit_and_the_row() {
    let text = |s: &str| Value::Str(s.into());
    let base = || {
        let mut report = site_report(3, &[(SITE, 2)]);
        *edit_field(&mut report, "migration_verdicts") = scoped_tier();
        report
    };
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    assert_eq!(grade(&base(), &shard).unwrap(), tier());
    for (list, field, value, why) in [
        ("not_verified", "state", text("waived"), "has no mismatch of it"),
        ("not_verified", "state", Value::Null, "no text `state`"),
        ("not_verified", "message", Value::Null, "no text `message`"),
        ("not_verified", "findings", text("3"), "no count `findings`"),
        ("not_verified", "indeterminate", Value::Int(-1), "no count `indeterminate`"),
        ("verified_by_outcome", "keys", Value::Null, "no count `keys`"),
        ("verified_by_outcome", "pattern_sites", Value::Int(1), "pattern sites"),
        ("migration_verdicts", "verdict", text("verified_by_guess"), "\"verified_by_guess\""),
        ("migration_verdicts", "reasons", Value::Null, "no array `reasons`"),
        ("migration_verdicts", "sites", Value::Null, "no array `sites`"),
    ] {
        let mut report = base();
        edit_row(&mut report, list, field, value);
        refused(&report, &shard, why);
        refused(&report, &shard, "[0], a.cpp (a): ");
    }
    // An unknown state is not one the tier or the harness can grade.
    let row = |state: &str| {
        object(&[
            ("observer", text("a")),
            ("state", text(state)),
            ("message", text("")),
            ("findings", Value::Int(0)),
            ("indeterminate", Value::Int(0)),
        ])
    };
    let report = |state| verify_report(&["a"], 1, 0, "incomplete", false, vec![row(state)]);
    let cause = "failed".to_owned();
    assert_eq!(grade(&report("failed"), &shard).unwrap(), VerifyVerdict::Indeterminate { cause });
    refused(&report("waived"), &shard, "not_verified[0], a.cpp (a): unknown state \"waived\"");
    // Residue that the migration row does not have as a reason.
    let mut residue = row("unverifiable");
    *edit_field(&mut residue, "message") = text("residue");
    let mut left = verify_report(&["a"], 1, 0, "incomplete", false, vec![residue]);
    let grades = |reason: &str| {
        Value::Array(vec![object(&[
            ("observer", text("a")),
            ("verdict", text("unverified")),
            ("sites", Value::Array(vec![])),
            ("reasons", Value::Array(vec![text(reason)])),
        ])])
    };
    *edit_field(&mut left, "migration_verdicts") = grades("residue");
    let independent = None;
    assert_eq!(grade(&left, &shard).unwrap(), VerifyVerdict::UnverifiedResidue { independent });
    *edit_field(&mut left, "migration_verdicts") = grades("coverage");
    refused(&left, &shard, "the reason `residue` is missing");
    // A row that names no unit, and a unit that no row grades.
    for (list, base) in [
        ("not_verified", report("failed")),
        ("verified_by_outcome", base()),
        ("migration_verdicts", base()),
    ] {
        let mut report = base.clone();
        edit_row(&mut report, list, "observer", Value::Null);
        let error = grade(&report, &shard).unwrap_err();
        assert!(error.contains(&format!("{list}[0]: no text `observer`")), "{error}");
        let mut report = base;
        edit_row(&mut report, list, "observer", text("b"));
        let error = grade(&report, &shard).unwrap_err();
        assert!(error.contains(&format!("{list}[0], b, which is not a judged unit")), "{error}");
    }
    let mut report = base();
    *edit_field(&mut report, "migration_verdicts") = Value::Array(vec![]);
    refused(&report, &shard, "`migration_verdicts` has no a.cpp");
    let mut report = verify_report(&["a"], 1, 0, "not_verified", false, vec![]);
    *edit_field(&mut report, "accepting_observers") = Value::Array(vec![]);
    refused(&report, &shard, "no row grades a.cpp");
    *edit_field(&mut report, "selected_observers") = Value::Array(vec![]);
    refused(&report, &shard, "`selected_observers` has no a.cpp");
    let mut report = base();
    *edit_field(&mut report, "verdict") = text("passed");
    let error = grade(&report, &shard).unwrap_err();
    assert!(error.contains("unknown run verdict") && error.contains("passed"), "{error}");
}

/// A list with one unit twice has two grades for it. Neither is used.
#[test]
fn wp562_a_unit_listed_twice_is_refused() {
    let shard = Ok(accepted(2, &[(SITE, 2)]));
    let mut report = site_report(3, &[(SITE, 2)]);
    *edit_field(&mut report, "migration_verdicts") = scoped_tier();
    assert_eq!(grade(&report, &shard).unwrap(), tier());
    let twice = |report: &Value, list: &str| {
        let mut report = report.clone();
        let Value::Array(rows) = edit_field(&mut report, list) else { unreachable!() };
        rows.push(rows[0].clone());
        report
    };
    for list in ["not_verified", "verified_by_outcome"] {
        refused(
            &twice(&report, list),
            &shard,
            &format!("{list}[1], a.cpp (a): it is listed twice"),
        );
    }
    refused(&twice(&report, "migration_verdicts"), &shard, "migration_verdicts[1], a.cpp (a): ");
    let clean = verify_report(&["a"], 1, 1, "verified", false, vec![]);
    assert_eq!(grade(&clean, &shard).unwrap(), VerifyVerdict::Accepted);
    refused(&twice(&clean, "accepting_observers"), &shard, "has a.cpp (a) twice");
    let error = grade(&twice(&clean, "selected_observers"), &shard).unwrap_err();
    assert!(error.contains("2 row(s) of 1 unit(s)"), "{error}");
    // A unit that is accepted and is not.
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    let mut both = verify_report(&["a"], 1, 1, "not_verified", false, vec![rows.remove(0)]);
    *edit_field(&mut both, "accepting_observers") = Value::Array(vec![Value::Str("a".into())]);
    refused(&both, &shard, "it is also in `accepting_observers`");
}

/// A report file that is cut short, empty or of another shape stops the
/// run, and the transcript names each unit that has no verdict.
#[test]
fn wp562_an_unreadable_report_fails_the_run_and_names_the_units() {
    let fx = MigrateFixture::new(false);
    let path = fx.stage.join("verify-report.json");
    let whole = fs::read(&path).unwrap();
    let cut = &whole[..whole.len() / 2];
    for (bytes, why) in [
        (cut, "malformed slip verify report"),
        (b"", "malformed slip verify report"),
        (b"null", "slip verify report is not an object"),
        (b"[]", "slip verify report is not an object"),
        (b"{}", "slip verify report has mismatched plan"),
    ] {
        fs::write(&path, bytes).unwrap();
        let mut out = Vec::new();
        let ran = migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out);
        assert!(matches!(&ran, Err(Failure::Error(e)) if e.contains(why)), "{why}: {ran:?}");
        let out = String::from_utf8(out).unwrap();
        let line = out.lines().find(|l| l.contains("no verdict for 4 unit(s): ")).expect(&out);
        for unit in ["ok_tu", "clang_rejected_tu", "verify_rejected_tu", "indeterminate_tu"] {
            assert!(line.contains(&format!("{unit}.cpp")), "{line}");
        }
        assert_judge_run_error(&fx);
    }
}

/// A verify shard whose verdict Rule S and the pairs waive in full, as
/// `slip verify` writes one: one substitution, `sites` and `pairs`.
pub(super) fn waived_shard(
    mut shard: slip_model::Shard,
    pre: Digest,
    rules: Digest,
    sites: &[(&str, u64)],
    findings: u64,
) -> slip_model::Shard {
    let digest = |n: u64| content_digest(format!("wp562-{n}").as_bytes());
    let (removed, added) = (Digest([1; 32]), Digest([2; 32]));
    let total = findings + 3;
    let finding = |kind, key, n| {
        let (pre, post) = match kind {
            FindingKind::Removed => (Some(digest(n)), None),
            FindingKind::Added => (None, Some(digest(n))),
            _ => (Some(digest(n)), Some(digest(n + 100))),
        };
        let file = shard.inputs.as_ref().unwrap()[0].path.clone();
        Finding { kind, key: Some(key), file, pre, post, name: "x".to_owned(), location: None }
    };
    let mut listed = vec![
        finding(FindingKind::DerivedIndeterminate, digest(50), 50),
        finding(FindingKind::Removed, removed, 51),
        finding(FindingKind::Added, added, 52),
    ];
    listed.extend((0..findings).map(|n| finding(FindingKind::DerivedChanged, digest(n), n)));
    listed.sort_by_key(|f| (f.kind.rank(), f.key));
    shard.counters = [
        ("verify.findings", total),
        ("verify.findings.added", 1),
        ("verify.findings.changed", 0),
        ("verify.findings.derived_changed", findings),
        ("verify.findings.derived_indeterminate", 1),
        ("verify.findings.derived_only_post", 0),
        ("verify.findings.derived_only_pre", 0),
        ("verify.findings.indeterminate", 0),
        ("verify.findings.nominations", 2),
        ("verify.findings.nominations_clear", 2),
        ("verify.findings.removed", 1),
        ("verify.outcome.waived", total),
        ("verify.sites.accepted", findings),
    ]
    .into_iter()
    .map(|(name, value)| slip_model::Counter { name: name.to_owned(), value })
    .collect();
    let waived = |cause: &str, kind: &str, keys| Waived {
        cause: cause.to_owned(),
        kind: kind.to_owned(),
        keys,
    };
    let mut rows: Vec<_> = sites.iter().map(|&(s, n)| waived(DECLARED_SITE, s, n)).collect();
    rows.push(waived("nomination/clear", "using_directive", 2));
    rows.push(waived("substitution/unaccounted", "deduction", 1));
    shard.by_outcome = Some(ByOutcome {
        keys: total,
        waived: rows,
        templates: vec![WaivedTemplate { name: "x".to_owned(), keys: 1 }],
        templates_more: 0,
        nominations: vec![ClearedNomination {
            removed,
            added,
            sites: vec![DirectiveSite { file: b"a.cpp".to_vec(), line: 17, column: 1 }],
        }],
    });
    shard.verdict = Some(Verdict {
        kind: VerdictKind::Mismatch,
        pre,
        rules,
        reason: String::new(),
        only_pre: 0,
        only_post: 0,
        used: Vec::new(),
        total,
        findings: listed,
    });
    shard.validate().unwrap();
    shard
}

/// The audit's own report, checked against the shard its run record names.
#[test]
fn wp562_the_run_reads_the_accepted_sites_from_the_verify_shard() {
    let fx = MigrateFixture::new(false);
    list_by_outcome(&fx, &["verify_rejected_tu.cpp"]);
    let path = fx.stage.join("verify-report.json");
    let mut report = read_json(&path);
    let Value::Array(tier) = edit_field(&mut report, "verified_by_outcome") else { unreachable!() };
    let id = get_field(&tier[0], "observer").and_then(Value::as_str).unwrap().to_owned();
    let Value::Array(rows) = edit_field(&mut report, "not_verified") else { unreachable!() };
    let row = rows
        .iter_mut()
        .find(|row| get_field(row, "observer").and_then(Value::as_str) == Some(&id))
        .unwrap();
    *edit_field(row, "findings") = Value::Int(5);
    *edit_field(row, "indeterminate") = Value::Int(1);
    add_pair(&mut report, vec![directive(1, 2, 17)]);
    declare(&mut report, &[(SITE, 2)]);
    write_json(&path, &report);

    let observer = Digest::from_hex(&id).unwrap();
    let empty = || {
        let mut shard = wp480_empty_shard(observer, Phase::Verify, 1);
        shard.inputs =
            Some(vec![FileRef { path: b"a.cpp".to_vec(), size: 1, content: content_digest(b"a") }]);
        shard.digests = Some(slip_model::digests::Digests {
            scheme: slip_model::digests::SCHEME,
            tu: slip_model::digests::tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        });
        shard.names = Some(slip_model::names::Names::default());
        shard.binding = Some(slip_model::agreement::Binding {
            overlay: Some(content_digest(b"overlay")),
            declared: content_digest(b"declared"),
            pre: 0,
        });
        shard
    };
    let make = |sites: &[(&str, u64)], n| {
        waived_shard(empty(), content_digest(b"pre"), content_digest(b"rules"), sites, n).to_bytes()
    };
    let good = make(&[(SITE, 2)], 2);
    // The stand-in stores this file as the observer's verify shard.
    let stored = fx.stage.join("site.shard");
    let hook = format!(
        "mkdir -p \"$store/shards/$plan/verify.1\"\n\
         if [ -f \"$STAGE/site.shard\" ]; then\n  \
         cp \"$STAGE/site.shard\" \"$store/shards/$plan/verify.1/{id}.shard\"\nfi\n\
         cat \"$STAGE/verify-published-run-line\"\n"
    );
    fs::write(fx.stage.join("verify-run-hook"), hook).unwrap();
    let name_shard = |shard: Option<Digest>| {
        replace_judge_record(&fx, "verify", |record| {
            let job = record.jobs.iter_mut().find(|job| job.observer == observer).unwrap();
            job.shard = shard;
        });
    };
    let id_of = |bytes: &[u8]| slip_model::formats::content_id(bytes).unwrap();
    name_shard(Some(id_of(&good)));
    fs::write(&stored, &good).unwrap();
    let mut out = Vec::new();
    let ok = migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out).unwrap();
    let transcript = String::from_utf8_lossy(&out);
    assert!(ok, "{transcript}");
    let result = fixture_result(&fx);
    let row = row_named(&result, "main", "verify_rejected_tu.cpp");
    let outcome = get_field(row, "outcome").and_then(Value::as_str);
    assert_eq!(outcome, Some("verified_by_outcome"), "{transcript}");
    fs::remove_file(result_path(&fx.repo, "mini", "legacy", "acme")).unwrap();

    let fails = |why: &str| {
        let mut out = Vec::new();
        let ran = migrate::run(&fx.repo, &fixture_args(&fx, "1"), &fx.env(), &mut out);
        let Err(Failure::Error(error)) = ran else { panic!("{why}: {ran:?}") };
        for part in [why, "verified_by_outcome[0], ", "verify_rejected_tu.cpp"] {
            assert!(error.contains(part), "{part:?} is not in: {error}");
        }
        assert_judge_run_error(&fx);
    };
    // Another shard than the record names, with the same waiver.
    let mut other = slip_model::Shard::from_bytes(&good).unwrap();
    other.outcome.warnings = 1;
    fs::write(&stored, other.to_bytes()).unwrap();
    fails("not the one the run record names");
    // One accepted finding fewer than the report waives.
    let fewer = make(&[(SITE, 1)], 1);
    fs::write(&stored, &fewer).unwrap();
    name_shard(Some(id_of(&fewer)));
    fails("waives 2 finding(s) and verify accepted 1");
    // The shard has the sites at other places.
    let moved = make(&[("d.h:4:1", 2)], 2);
    fs::write(&stored, &moved).unwrap();
    name_shard(Some(id_of(&moved)));
    fails("accepted nothing at the declared site d.h:2:3");
    // Rule S writes no count when it accepts nothing.
    let mut uncounted = slip_model::Shard::from_bytes(&good).unwrap();
    uncounted.counters.retain(|c| c.name != "verify.sites.accepted");
    let uncounted = uncounted.to_bytes();
    fs::write(&stored, &uncounted).unwrap();
    name_shard(Some(id_of(&uncounted)));
    fails("its verify shard has no verify.sites.accepted");
    let plain = empty().to_bytes();
    fs::write(&stored, &plain).unwrap();
    name_shard(Some(id_of(&plain)));
    fails("its verify shard waives nothing");
    fs::write(&stored, &good[..good.len() / 2]).unwrap();
    fails("its verify shard is invalid");
    fs::remove_file(&stored).unwrap();
    name_shard(Some(id_of(&good)));
    fails("its verify shard is not in the store");
    name_shard(None);
    fails("the verify run record names no shard for it");
}

/// The last attempt's shard counts, as in the run record's other readers.
#[test]
fn wp562_the_last_attempt_names_the_shard() {
    let fx = MigrateFixture::one_edit();
    let mut record =
        RunRecord::from_bytes(&fs::read(judge_record_path(&fx, "verify")).unwrap()).unwrap();
    let observer = record.jobs[0].observer;
    let mut retry = record.jobs[0].clone();
    record.jobs[0].shard = None;
    retry.attempt += 1;
    retry.shard = Some(content_digest(b"second"));
    record.jobs.push(retry);
    let last = xtask::corpus::accepted_sites::last_shards(&record);
    assert_eq!(last[&observer], Some(content_digest(b"second")));
    // An observer that is not an id, and one that the record does not have.
    let shards = VerifyShards { store: &fx.stage, plan: TEST_VERIFY_PLAN, round: 1, last };
    let error = |observer: &str| shards.accepted_sites(observer).unwrap_err();
    assert!(error("a").contains("not an id"), "{}", error("a"));
    let other = content_digest(b"other").to_string();
    assert!(error(&other).contains("names no shard"), "{}", error(&other));
}

/// `--iteration` builds the report from the tool's own judge shards and
/// reads the accepted sites from the same ones.
#[test]
fn wp562_iteration_classifies_a_declared_site_waiver() {
    let fx = MigrateFixture::one_edit();
    let round = TOOL_JUDGE_PRE_ROUND + 1;
    install_tool_judge_verify_artifacts(&fx, round, false, false);
    let summary = read_json(&fx.stage.join("summary.json"));
    let plan_id = Digest::from_hex(get_field(&summary, "plan").unwrap().as_str().unwrap()).unwrap();
    let edited = get_field(&summary, "units")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|unit| get_field(unit, "edited") == Some(&Value::Bool(true)))
        .and_then(|unit| get_field(unit, "observer"))
        .and_then(Value::as_str)
        .unwrap();
    let observer = Digest::from_hex(edited).unwrap();
    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let bytes = store.read_shard(&plan_id, Phase::Verify, round, &observer).unwrap().unwrap();
    let shard = slip_model::Shard::from_bytes(&bytes).unwrap();
    let verdict = shard.verdict.clone().unwrap();
    let shard = waived_shard(shard, verdict.pre, verdict.rules, &[(SITE, 2)], 2).to_bytes();
    store.publish_shard(&plan_id, Phase::Verify, round, &observer, &shard).unwrap();
    drop(store);
    let run_path =
        store_dir.join("runs").join(plan_id.to_string()).join(format!("verify.{round}.1.run"));
    let mut record = RunRecord::from_bytes(&fs::read(&run_path).unwrap()).unwrap();
    record.jobs.iter_mut().find(|job| job.observer == observer).unwrap().shard =
        Some(slip_model::formats::content_id(&shard).unwrap());
    fs::write(&run_path, record.to_bytes()).unwrap();

    let mut args = fixture_args(&fx, "1");
    args.push("--iteration".to_owned());
    let mut out = Vec::new();
    let ran = migrate::run(&fx.repo, &args, &fx.env(), &mut out);
    let out = String::from_utf8(out).unwrap();
    assert!(matches!(ran, Ok(true)), "{ran:?}\n{out}");
    let path = xtask::corpus::iteration::iteration_result_path(&result_path(
        &fx.repo, "mini", "legacy", "acme",
    ));
    let result = read_json(&path);
    let row = row_named(&result, "main", "ok_tu.cpp");
    let outcome = get_field(row, "outcome").and_then(Value::as_str);
    assert_eq!(outcome, Some("verified_by_outcome"), "{out}");
}

/// `--iteration` refuses an overlay whose migration scope it cannot build,
/// as `slip verify` does. It never grades the units without that scope.
#[test]
fn wp562_iteration_refuses_an_overlay_without_a_migration_scope() {
    let fx = MigrateFixture::one_edit();
    let round = TOOL_JUDGE_PRE_ROUND + 1;
    install_tool_judge_verify_artifacts(&fx, round, false, false);
    let summary = read_json(&fx.stage.join("summary.json"));
    let id = |field| Digest::from_hex(get_field(&summary, field).unwrap().as_str().unwrap());
    let (plan_id, overlay_id) = (id("plan").unwrap(), id("overlay").unwrap());
    let store_dir = fx.stage.join("store");
    let store = Store::open(&store_dir, Access::Exclusive).unwrap();
    let plan = Plan::from_bytes(&store.read_plan(&plan_id).unwrap().unwrap()).unwrap();
    let bytes = store.read_object(Object::Overlay, &overlay_id).unwrap().unwrap();
    let mut overlay = Overlay::from_bytes(&bytes).unwrap();
    // Two readers of one site that do not agree whether D-1 alone needs it.
    let file = &mut overlay.files[0];
    let span =
        OverlaySpan { pre_lo: 0, pre_hi: file.pre.size, post_lo: 0, post_hi: file.post.size };
    file.spans = vec![span];
    let key = content_digest(b"wp562");
    overlay.spellings = vec![Obligation { file: 0, lo: span.post_lo, hi: span.post_hi, key }];
    let mut observers: Vec<_> = plan.observers.iter().map(|o| o.id).collect();
    observers.sort_unstable();
    overlay.spelling_roles = [(observers[0], true), (observers[1], false)]
        .map(|(observer, candidate_only)| SpellingRole {
            spelling: 0,
            observer,
            role: 0,
            pre_lo: span.pre_lo,
            pre_hi: span.pre_hi,
            candidate_only,
        })
        .to_vec();
    let overlay_id = store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
    drop(store);
    let selected: Vec<_> = plan.observers.iter().collect();
    let error = xtask::corpus::iteration::read_tool_judge_report(
        &store_dir,
        &plan,
        plan_id,
        overlay_id,
        &fx.stage.join("declared.decl"),
        round,
        &selected,
    )
    .unwrap_err();
    assert!(error.contains("invalid migration spelling scope"), "{error}");
}
