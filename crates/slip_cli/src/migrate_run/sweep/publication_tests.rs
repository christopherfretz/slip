//! WP-463. Hold every candidate slot confirmed and the definite rejection
//! set empty. Vary one reader fact at the publication decision itself.
use super::*;
use slip_verify::run::migration::{MigrationReason, MigrationVerdict};
use slip_verify::run::{Header, Report, RunVerdict};

const READER: Digest = Digest([1; 32]);

fn checked() -> MigrationReport {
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
        unparsed_files: BTreeSet::new(),
        failed_spellings: BTreeSet::new(),
    }
}

fn allowed(checked: &MigrationReport) -> bool {
    publishable(checked, &publication::Verdict::default(), 1, 1)
}

#[test]
fn wp463_kept_spelling_vetoes_confirmed_slots_and_names_the_cause() {
    let mut result = checked();
    assert!(allowed(&result));
    result.observers[0].reasons.insert(MigrationReason::Spelling);
    assert!(!allowed(&result));
    let report = Report::new(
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
    );
    let blame = run_wide(&result, &report);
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
