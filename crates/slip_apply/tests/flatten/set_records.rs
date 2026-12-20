//! R5. Label each byte of the intermediate image with its original
//! interval. A point asks the byte on its right, or EOF.
use super::*;
use slip_model::Counter;
use slip_model::edits::{Instance, PinEntry, PinSite, Reason, Report, Role, Severity, Subject};
use slip_model::editset::{Cause, Exempt, InsertRefusal, InsertSite, Refusal, Reported, Seen};
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::overlay::ResidueSite;

fn decorate(set: &mut EditSet, p: Place) {
    let who = d(set.round as u8);
    set.changed.push(Exempt {
        key: who,
        place: p,
        reason: b"changed".to_vec(),
        in_force: true,
        observers: 1,
        first: vec![who],
    });
    set.instances.push(Seen {
        instance: Instance {
            place: p,
            spec: Some(who),
            display: "sample".into(),
            subjects: vec![],
        },
        observers: 1,
        first: vec![who],
    });
    set.reports.push(Reported {
        report: Report {
            place: Some(p),
            severity: Severity::Note,
            message: vec![b'a' + set.round as u8],
            attached: false,
        },
        observers: 1,
        first: vec![who],
    });
}

fn sample(first_insert: bool) -> (MemFiles, EditSet, EditSet) {
    let t0 = MemFiles::from_pairs(&[(b"/a", b"abcd")]);
    let pieces = vec![Piece::Literal(b"pq ".to_vec())];
    let first = if first_insert {
        make_set(
            1,
            vec![t0.file_ref(b"/a")],
            vec![],
            vec![make_insert(0, 0, Side::Before, 0, TokenRange { lo: 0, hi: 4 }, pieces)],
        )
    } else {
        make_set(1, vec![t0.file_ref(b"/a")], vec![make_edit(0, 0, 1, pieces)], vec![])
    };
    let base = settle_to_flat(&first, 1, &t0).unwrap();
    let mut next = make_set(
        2,
        post_file_refs(&base, &t0).unwrap(),
        vec![make_edit(0, 0, 2, vec![Piece::Literal(b"z".to_vec())])],
        vec![],
    );
    decorate(&mut next, Place { file: 0, lo: 0, hi: 2 });
    next.validate().unwrap();
    (t0, base, next)
}

#[test]
fn m4_later_pass_image_claims_and_last_pass_counters() {
    let (files, base, mut next) = sample(false);
    next.counters.push(Counter { name: "count".into(), value: 77 });
    next.unparsed.push(d(9));
    next.kept.push(Place { file: 0, lo: 3, hi: 4 });
    next.validate().unwrap();
    let flat = flatten(&base, &next, 2, &files).unwrap();
    assert_i4(&base, &next, &flat, &files).unwrap();
    let p = Place { file: 0, lo: 0, hi: 1 };
    assert_eq!(flat.changed.first().map(|c| (c.place, c.in_force)), Some((p, true)));
    assert_eq!(flat.reports[0].report.place, Some(p));
    assert_eq!(flat.instances[0].instance.place, p);
    assert_eq!(flat.counters, next.counters);
    assert_eq!(flat.unparsed, next.unparsed);
    assert!(flat.kept.is_empty());
}

#[test]
fn m4_claim_wholly_inside_inserted_text() {
    let (files, base, next) = sample(true);
    let flat = flatten(&base, &next, 2, &files).unwrap();
    assert_i4(&base, &next, &flat, &files).unwrap();
    let point = Place { file: 0, lo: 0, hi: 0 };
    assert_eq!(flat.reports[0].report.place, Some(point));
    assert_eq!(flat.changed[0].place, point);
    assert!(!flat.changed[0].in_force);
    assert_eq!(flat.instances[0].instance.place, point);
}

#[test]
fn m4_instance_survives_a_wider_live_edit() {
    let (files, mut base, mut next) = sample(false);
    let mut seen = next.instances.pop().unwrap();
    seen.instance.place.hi = 1;
    base.instances.push(seen);
    base.validate().unwrap();
    next.edits[0].hi = 4;
    next.validate().unwrap();
    let flat = flatten(&base, &next, 2, &files).unwrap();
    assert_i4(&base, &next, &flat, &files).unwrap();
    assert_eq!((flat.edits[0].lo, flat.edits[0].hi), (0, 2));
    assert_eq!(flat.instances, base.instances);
}

fn subject(id: Digest) -> Subject {
    Subject { id, rule: None, role: Role::Seed, of: vec![], flags: 0, display: "unit".into() }
}

#[test]
fn m4_reject_disagreement_in_identity_tables() {
    let (files, mut base, mut next) = sample(false);
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"old".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"new".to_vec()),
    };
    base.subjects.push(subject(d(7)));
    base.rules.push(rule);
    next.subjects = base.subjects.clone();
    next.rules = base.rules.clone();
    base.validate().unwrap();
    next.validate().unwrap();
    flatten(&base, &next, 2, &files).unwrap();
    let mut accepted = Vec::new();
    for field in ["plan", "transform", "subject", "rules"] {
        let mut bad = next.clone();
        match field {
            "plan" => bad.plan = d(8),
            "transform" => bad.transform = d(9),
            "subject" => bad.subjects[0].display = "other".into(),
            _ => bad.rules[0].to_name = Name::Identifier(b"other".to_vec()),
        }
        bad.validate().unwrap();
        if flatten(&base, &bad, 2, &files).is_ok() {
            accepted.push(field);
        }
    }
    assert!(accepted.is_empty(), "{accepted:?}");
}
