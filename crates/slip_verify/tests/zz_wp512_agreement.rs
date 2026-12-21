//! Review probe: created-import evidence under a rule that is not a
//! namespace rule fails the observer (it never discharges a direct count).
mod common;

use common::{Run, rule, used};
use slip_model::agreement::{CreatedImport, How};
use slip_model::declared::Declared;
use slip_model::keys::KeyKind;
use slip_verify::run::{Report, RunVerdict, State};

fn count(r: &Report, st: State) -> u64 {
    r.states()[State::ALL.iter().position(|&x| x == st).unwrap()]
}

#[test]
fn zz_wp512_created_import_under_a_function_rule_fails_the_observer() {
    let keys = [common::named_key(How::Direct, 0, 0), common::named_key(How::Direct, 0, 1)];
    let mut run = Run::new(vec![], None);
    run.plan_observers = 1;
    run.declared = Declared::new(
        vec![rule(KeyKind::Function, "f", "g")],
        vec![],
        keys.to_vec(),
        vec![],
    )
    .unwrap();
    let mut s = run.verified(1);
    let u = s.rule_use.as_mut().unwrap();
    u.uses.push(used(0, 1, 2));
    u.created.push(CreatedImport { rule: 0, declaration: keys[0], shadow: keys[1], resolved: true });
    s.verdict.as_mut().unwrap().used = keys.to_vec();
    let s = common::with_named(&s);
    let mut report = run.report();
    let obs = s.observer;
    report.add(&obs, b"/m/01.cc", Some(&common::with_named(&s)), common::MAP_OK);
    assert_eq!(count(&report, State::Failed), 1, "{}", report.to_text());
    assert_ne!(report.verdict(), RunVerdict::Verified);
}
