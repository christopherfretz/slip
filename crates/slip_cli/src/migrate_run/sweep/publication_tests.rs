//! WP-463. Hold every candidate slot confirmed and the definite rejection
//! set empty. Vary one reader fact at the publication decision itself.
use super::*;
use slip_verify::run::migration::{MigrationReason, MigrationVerdict};
use slip_verify::run::{Header, Report, RunVerdict};

const READER: Digest = Digest([1; 32]);

pub(super) fn checked() -> MigrationReport {
    MigrationReport {
        verdict: RunVerdict::NotVerified,
        run_wide_failure: true,
        observers: vec![MigrationVerdict {
            observer: READER,
            tier: MigrationTier::Unverified,
            reasons: BTreeSet::new(),
            sites: BTreeSet::new(),
        }],
        sites: vec![SiteAnswer::Confirmed],
        unattributed: BTreeSet::new(),
        ambiguity_candidates: BTreeSet::new(),
        parsed_readers: BTreeSet::from([READER]),
        failed_spellings: BTreeSet::new(),
        unparsed_files: BTreeSet::new(),
    }
}

fn allowed(checked: &MigrationReport) -> bool {
    let verdict = publication::Verdict { checked: true, ..publication::Verdict::default() };
    publishable(checked, &verdict, 1, 1)
}

#[test]
fn wp471_unchecked_or_missing_verdict_vetoes_confirmed_slots() {
    let result = checked();
    assert!(allowed(&result));
    let mut verdict = publication::Verdict::default();
    assert!(!publishable(&result, &verdict, 1, 1));
    verdict.checked = true;
    verdict.missing.insert(READER);
    assert!(!publishable(&result, &verdict, 1, 1));
}

#[test]
fn wp463_kept_spelling_vetoes_confirmed_slots_and_names_the_cause() {
    let mut result = checked();
    assert!(allowed(&result));
    result.observers[0].reasons.insert(MigrationReason::Spelling);
    assert!(!allowed(&result));
    let report = report();
    let row = blame::Round::default().json(1, &READER, &result, &report);
    let blame = row.get("run_wide").unwrap();
    assert_eq!(blame.get("reasons"), Some(&Value::Array(vec![Value::Str("spelling".into())])));
}

#[test]
fn wp463_unknown_coverage_blocks_even_a_parsed_reader() {
    // A global coverage gap can be attached to a parsed reader. Keep
    // the slot answer fixed to isolate this test from site observation.
    let mut result = checked();
    assert!(allowed(&result));
    result.observers[0].reasons.insert(MigrationReason::Coverage);
    assert!(!allowed(&result));
}

#[test]
fn wp463_reader_without_a_post_parse_needs_unchanged_evidence() {
    // A syntax error normally also gives a definite rejection. Exercise
    // the missing parse independently so neither guard masks the other.
    let mut result = checked();
    result.parsed_readers.clear();
    assert!(!allowed(&result));
    result.observers[0].tier = MigrationTier::Unchanged;
    assert!(allowed(&result));
}

#[test]
fn wp553_open_pending_group_vetoes_an_otherwise_publishable_image() {
    use super::super::issues::{Issue, Source};
    use super::super::publication::{Decision, Verdict, decide};
    let checked = checked();
    let empty = BTreeSet::new();
    let mut verdict = Verdict { checked: true, ..Verdict::default() };
    // No direct reader rejection or refuted slot can mask either veto.
    assert!(publishable(&checked, &verdict, 1, 1));
    assert_eq!(decide(&empty, &empty, Some(&verdict)), Decision::Publish);
    verdict.issues.push(Issue::new("ownership_pending", Source::Missing, vec![]));
    assert!(!publishable(&checked, &verdict, 1, 1));
    assert_eq!(decide(&empty, &empty, Some(&verdict)), Decision::Repair);
}

#[test]
fn wp471_ownership_blocks_publication_even_when_every_slot_is_confirmed() {
    let mut result = checked();
    assert!(allowed(&result));
    result.observers[0].reasons.insert(MigrationReason::Ownership);
    assert!(!allowed(&result));
}

fn report() -> Report {
    Report::new(
        Header {
            plan: Digest([2; 32]),
            round: 1,
            declared: Digest([3; 32]),
            rules: Digest([4; 32]),
            image: vec![],
            limit: 64,
            locate: 16,
            plan_observers: 1,
            run: b"/run".to_vec(),
        },
        &Declared::none(),
    )
}

#[test]
fn wp471_run_wide_lists_issues_even_without_a_global_failure() {
    let report = report();
    let mut result = checked();
    result.run_wide_failure = false;
    let evidence = |checked: &MigrationReport| {
        let row = blame::Round::default().json(1, &READER, checked, &report);
        row.get("run_wide").unwrap().clone()
    };
    assert_eq!(evidence(&result), Value::Null);
    for cause in [MigrationReason::Ownership, MigrationReason::Spelling] {
        result.observers[0].reasons = BTreeSet::from([cause]);
        if cause == MigrationReason::Spelling {
            result.failed_spellings.insert(0);
        }
        assert_eq!(
            evidence(&result).get("reasons"),
            Some(&Value::Array(vec![Value::Str(cause.name().into())]))
        );
    }
}

/// WP-574 (`spec/migrate.md` §8.3): the readers without a verdict are those verify left
/// unverified, those the image only nominated and those with no pre-image, each once
/// with every reason. A rejected or a missing reader is not among them.
#[test]
fn wp574_every_kind_of_reader_without_a_verdict_is_listed() {
    let id = |n: u8| Digest([n; 32]);
    let mut verdict = publication::Verdict { checked: true, ..publication::Verdict::default() };
    assert!(verdict.no_verdict().is_empty());
    verdict.unverified.insert(id(1), BTreeSet::from(["stale", "coverage"]));
    verdict.unverified.insert(id(2), BTreeSet::from(["mismatch"]));
    verdict.nomination_only.insert(id(2));
    verdict.no_pre_image.insert(id(3));
    verdict.missing.insert(id(4));
    let listed: Vec<_> = verdict.no_verdict().into_iter().collect();
    let want: [(Digest, &[&'static str]); 3] = [
        (id(1), &["coverage", "stale"]),
        (id(2), &["mismatch", "nomination_only"]),
        (id(3), &["pre_image_unavailable"]),
    ];
    assert_eq!(listed, want.map(|(id, reasons)| (id, reasons.iter().copied().collect())));
}
