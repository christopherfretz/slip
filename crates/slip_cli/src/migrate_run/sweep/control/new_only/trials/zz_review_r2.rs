//! Review probe (not a permanent test). WP-558.md: "Missing witness
//! information cannot certify a change." A directive whose Kiln witness
//! list is not exact (here: a dependent name looked up only at
//! instantiation) and whose reached set is empty.
use super::*;

fn with_witnesses(witnesses: slip_model::migrate::DirectiveWitnessRecord) -> Option<&'static str> {
    use slip_model::migrate::{
        DirectiveEntry, DirectiveScope, DirectivesFact, FactBlob, Facts,
    };
    let mut out = None;
    exercise(pair(), |e, at| {
        let row = DirectivesFact {
            entries: vec![DirectiveEntry {
                file_offset: 0,
                unit_pos: 0,
                scope: DirectiveScope::Namespace(vec![]),
                nominated: e.context.rule.from.clone(),
                reached: vec![],
                reached_unkeyed: false,
                witnesses,
                before_sample: vec![],
                has_more_before: false,
                before_unkeyed: false,
                before_nested_sample: vec![],
                has_more_before_nested: false,
                before_nested_unkeyed: false,
                after_sample: vec![],
                has_more_after: false,
                after_unkeyed: false,
            }],
        }
        .into_row();
        let blob = FactBlob::new(HEADER.to_vec(), vec![row]);
        let id = StoreBlobs(e.basis.store).put(&blob.to_bytes()).unwrap();
        let mut shard = Shard::from_json(
            &slip_model::json::parse(include_bytes!(
                "../../../../../../../slip_model/tests/golden/shard.json"
            ))
            .unwrap(),
        )
        .unwrap();
        shard.facts =
            Some(Facts { rule: e.context.rule.clone(), pp_complete: true, blobs: vec![id] });
        e.p.survey = blame::Survey::default();
        e.p.survey.observe(e.basis.store, &shard).unwrap();
        out = Some(match e.directive_form(at) {
            Some(Form::Blocked(r)) => r,
            Some(Form::NewOnly(..)) => "new_only_trial_offered",
            None => "none",
        });
    });
    out
}

#[test]
fn zz_wp558_r2_unknown_witnesses_do_not_certify_the_new_only_trial() {
    use slip_model::migrate::DirectiveWitnessGap as G;
    let mut bad = Vec::new();
    for gap in [G::DependentName, G::UnrecordedCandidates, G::ImplicitLookup, G::FailClosedPath] {
        let got = with_witnesses(slip_model::migrate::DirectiveWitnessRecord::Unknown { reasons: vec![gap] });
        eprintln!("{gap:?}: {got:?}");
        bad.extend((got != Some("old_directive_view_in_use")).then_some(gap));
    }
    assert!(bad.is_empty(), "trial offered under unknown witnesses: {bad:?}");
}

// Exact witness naming only a staying namespace found through the directive
// (e.g. `detail::` resolved through `using namespace legacy;`).
#[test]
fn zz_wp558_r2_a_namespace_witness_alone() {
    let got = with_witnesses(slip_model::migrate::DirectiveWitnessRecord::Exact {
        keys: vec![],
        namespaces: vec![vec![b"legacy".to_vec(), b"detail".to_vec()]],
        unkeyed: false,
    });
    eprintln!("namespace witness: {got:?}");
    assert_eq!(got, Some("old_directive_view_in_use"));
}

// M9-chosen: a judge nomination whose only rung is the single target
// (`::acme`, sweep/directives.rs:22-38 when the old root has no earlier
// opening) is not the generated pair; the WP's "exact generated pair"
// condition must keep the trial away from it.
#[test]
fn zz_wp558_r2_a_single_target_nomination_is_not_the_pair() {
    exercise(pair(), |e, at| {
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(1, literal(b"::acme"))],
            subjects: vec![KEY],
            unit: vec![],
        });
        let mut ladders = offers.reduce(|_, _| Base { rank: 0, start: true });
        assert!(ladders.advance(at));
        e.p.ladders.sites.insert(at.clone(), ladders.sites.remove(at).unwrap());
        assert_eq!(e.p.ladders.sites[at].number(), 1);
        assert_eq!(e.p.ladders.sites[at].rungs().len(), 2);
        assert!(e.directive_form(at).is_none());
    });
}
