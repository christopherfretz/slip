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

/// A provisional reader alone holds the image back at each gate: those of the
/// two judged modes and that of the ordinary one.
#[test]
fn wp730_a_provisional_reader_bars_every_gate() {
    let mut verdict = publication::Verdict { checked: true, ..publication::Verdict::default() };
    let publish = publication::Decision::Publish;
    let gates = |verdict: &publication::Verdict| {
        let ordinary = publication::decide(&BTreeSet::new(), &BTreeSet::new(), Some(verdict));
        [
            publishable(&checked(), verdict, 1, 1),
            verdict.accepts(),
            verdict.accepts_all(),
            ordinary == publish,
        ]
    };
    assert_eq!(gates(&verdict), [true; 4]);
    verdict.provisional.readers.insert(READER, b"/m.cpp".to_vec());
    assert_eq!(gates(&verdict), [false; 4]);
}

/// A slot or a reader without an answer is no answer, however good the
/// others are.
#[test]
fn wp584_every_slot_and_every_reader_must_have_an_answer() {
    let result = checked();
    let verdict = publication::Verdict { checked: true, ..publication::Verdict::default() };
    assert!(publishable(&result, &verdict, 1, 1));
    assert!(!publishable(&result, &verdict, 2, 1), "a slot is missing");
    assert!(!publishable(&result, &verdict, 1, 2), "a reader is missing");
    let none = MigrationReport { sites: vec![], observers: vec![], ..checked() };
    assert!(publishable(&none, &verdict, 0, 0));
}

/// The blame counts a refuted slot too. This rule does not lean on it.
#[test]
fn wp584_a_slot_without_a_confirmed_answer_is_not_published() {
    for answer in [SiteAnswer::Refuted, SiteAnswer::Unobserved, SiteAnswer::Blinded] {
        let result = MigrationReport { sites: vec![answer], ..checked() };
        assert!(!allowed(&result), "{answer:?}");
    }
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

pub(super) fn report() -> Report {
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
