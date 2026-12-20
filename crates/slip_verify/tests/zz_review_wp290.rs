//! Review probes for WP-290 (`spec/verify.md` §9.3): section 44 bars the
//! run exactly when the declaration has a namespace rule, and otherwise
//! is the limit `open_configuration`, stored in the result.

mod common;

use common::{Run, SetFacts, overlay_for, result_of, rule, set};
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::result::{RunVerdict, State, TransformResult};
use slip_verify::conclude::{Facts, Scan, conclude};
use slip_verify::run::{Report, ownership_pending_blocks};

fn pending() -> slip_model::ownership::Pending {
    slip_model::ownership::Pending {
        causes: vec!["unsupported kiln/skipped-include-rows".to_owned()],
        file: b"/s/dep/dep.h".to_vec(),
        line: 1,
        column: 1,
    }
}

/// A report of `run` whose shards are added in the order given (plan
/// order), each `verified` with section 44.
fn report_with_pending(run: &Run, observers: &[u8]) -> Report {
    let mut r = run.report();
    for &o in observers {
        let mut s = run.verified(o);
        s.ownership_pending = Some(pending());
        s.validate().unwrap();
        r.add(&s.observer, b"/m.cc", Some(&s), common::MAP_OK);
    }
    r
}

/// A namespace rule declared inside a namespace (`relocate n::sys =>
/// n :: os`: parent `Unit`) sorts after a rule at the root (`relocate f =>
/// g`, parent `Root`), so it is not the table's first rule. The run still
/// has a namespace rule, and section 44 still bars it.
#[test]
fn zz_nested_namespace_rule_after_a_root_rule_still_blocks() {
    let n = common::d(0x77);
    let ns = Rule {
        parent: Parent::Unit(n),
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"sys".to_vec()),
        disc: None,
        to_parent: Parent::Unit(n),
        to_name: Name::Identifier(b"os".to_vec()),
    };
    let rules = vec![ns, rule(KeyKind::Function, "f", "g")];
    let declared = common::declared(rules.clone());
    let kinds: Vec<KeyKind> = declared.rules().rules().iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [KeyKind::Function, KeyKind::Namespace], "the namespace rule sorts last");
    assert!(ownership_pending_blocks(&declared), "a namespace rule is in the table");
    let s = set(SetFacts::default());
    let mut run = Run::new(rules, Some(overlay_for(&s)));
    run.plan_observers = 1;
    let r = report_with_pending(&run, &[0xa0]);
    assert_eq!(r.ownership_pending().count(), 1);
    assert_eq!(r.open_configurations().count(), 0);
    assert_eq!(r.verdict(), RunVerdict::NotVerified);
}

/// Two observers with section 44 under a rename rule only, in a plan
/// order (0xa1 then 0xa0) that is not the digest order: the result's
/// `limits` are strictly ascending by `(kind, observer)` (§8.5), the
/// result validates and round trips, and the run is verified.
#[test]
fn zz_two_limits_out_of_digest_order_are_stored_ascending() {
    let s = set(SetFacts::default());
    let mut run = Run::new(vec![rule(KeyKind::Function, "f", "g")], Some(overlay_for(&s)));
    run.plan_observers = 2;
    let r = report_with_pending(&run, &[0xa1, 0xa0]);
    assert_eq!(r.open_configurations().count(), 2);
    let f = Facts {
        set: &s,
        selected: 2,
        report: Some(&r),
        allow_unparsed: false,
        scan: Scan::Done(&[]),
    };
    let c = conclude(&f, Some(&overlay_for(&s)));
    assert_eq!(c.state, State::Verified);
    let observers: Vec<_> = c.limits.iter().map(|l| l.observer).collect();
    assert_eq!(observers, [common::d(0xa0), common::d(0xa1)], "ascending by observer");
    let result = result_of(&c, &s, false, false, &[]);
    assert_eq!(result.validate(), Ok(()));
    assert_eq!(TransformResult::from_bytes(&result.to_bytes()).unwrap(), result);
}
