//! Review probes (not permanent tests).
use super::*;

fn fresh_site(run: &mut Run) -> Site {
    use slip_reduce::ladder::{Piece, Proposal};
    let at = site(b"/fresh", 5, 6);
    let mut props = Proposals::default();
    props.add(Proposal {
        site: at.clone(),
        rungs: [b'a', b'b', b'c']
            .into_iter()
            .map(|c| (0, Rung::replace(vec![Piece::Literal(vec![c])])))
            .collect(),
        subjects: vec![KEY],
        unit: vec![],
    });
    run.p.ladders.sites.extend(props.reduce(|_, _| Base { rank: u32::MAX, start: false }).sites);
    at
}

fn dump(run: &Run, tag: &str, b: &blame::Round, more: bool) {
    let states: Vec<_> = run
        .elements()
        .iter()
        .map(|e| {
            format!(
                "{}:{}:{}:{:?}",
                e.kind,
                e.state,
                e.isolation.as_ref().map_or("-", |i| i.state),
                e.harmed.iter().map(|d| d.0[0]).collect::<Vec<_>>()
            )
        })
        .collect();
    eprintln!(
        "{tag}: more={more} uncharged={:?} stage={:?} states={states:?} writes={}",
        b.uncharged.iter().map(|d| d.0[0]).collect::<Vec<_>>(),
        b.isolation.as_ref().and_then(|v| v.get("stage").cloned()),
        run.writes().len()
    );
}

// The rollback carries an independent spelling step (WP-517). If that step
// newly rejects a reader with no link, does anything isolate or refute it?
#[test]
fn zz_rollback_independent_step_harm_is_judged() {
    let (mut run, slots) = pairs(2, false);
    let at = fresh_site(&mut run);
    let initial = run.writes().get(&at).cloned();
    // Bundle (two pairs) newly rejects THIRD with no link; `at` also fails.
    let (b, more) = run.judge_at(&[THIRD], Some(at.clone()));
    dump(&run, "bundle", &b, more);
    let stepped = run.writes().get(&at).cloned();
    eprintln!("stepped in rollback: {}", stepped != initial);
    // The rollback image: THIRD is clean (the bundle caused it), OTHER is newly
    // rejected by the independent step only. No route links anything.
    let mut last = run.judge(&[OTHER]);
    dump(&run, "rollback", &last.0, last.1);
    for step in 0..12 {
        if !last.1 {
            break;
        }
        // The pairs never harm OTHER; the step keeps OTHER rejected.
        let w = run.writes();
        let r: Vec<Digest> = if w.get(&at) != initial.as_ref() { vec![OTHER] } else { vec![] };
        last = run.judge(&r);
        dump(&run, &format!("step{step}"), &last.0, last.1);
    }
    let w = run.writes();
    eprintln!(
        "final: step kept={} pairs kept={:?}",
        w.get(&at) != initial.as_ref(),
        slots.iter().map(|s| w.contains_key(s)).collect::<Vec<_>>()
    );
    // Rule 1: no element adopted in a pass is accepted on that pass's evidence
    // while that pass newly rejected an uncharged reader; the rollback pass
    // newly rejected OTHER. Fail-closed expectation: the step is not kept while
    // OTHER stays rejected and charged to nobody.
    assert!(
        w.get(&at) == initial.as_ref(),
        "independent step adopted in the rollback stays in the image with OTHER rejected and uncharged"
    );
}

// Attack 4: a reader recorded as `not_caused` must be shown rejected without
// the bundle. Here the rollback's own independent step reproduces THIRD's
// exact rejection; the rollback is not "without the bundle" alone.
#[test]
fn zz_not_caused_on_a_rollback_with_an_independent_step() {
    let (mut run, _slots) = pairs(1, false);
    let at = fresh_site(&mut run);
    let (b, more) = run.judge_at(&[THIRD], Some(at.clone()));
    dump(&run, "bundle", &b, more);
    let (rollback, more) = run.judge(&[THIRD]);
    dump(&run, "rollback", &rollback, more);
    let not_caused = rollback.isolation.as_ref().unwrap().get("not_caused").cloned();
    eprintln!("not_caused={not_caused:?}");
    assert_eq!(
        not_caused,
        Some(keys(&BTreeSet::new())),
        "THIRD recorded not_caused on a rollback that carried a fresh independent step"
    );
}
