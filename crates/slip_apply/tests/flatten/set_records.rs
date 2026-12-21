//! R5. Label each byte of the intermediate image with its original
//! interval. A point asks the byte on its right, or EOF.
use super::*;
#[path = "generated_records.rs"]
mod generated_records;
pub(super) use generated_records::exercise as exercise_records;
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
    // The pass asks for an exemption. Once projected to a point there is
    // no original byte that can justify it in the judge's declaration.
    let ownership = slip_model::transform::Ownership {
        owned: vec![b"/a".to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    };
    let exemptions =
        |set: &EditSet| slip_reduce::declared(set, &ownership).unwrap().unwrap().changed().to_vec();
    assert_eq!(exemptions(&next), vec![d(2)]);
    assert!(exemptions(&flat).is_empty());
    assert_eq!(flat.reports.first().and_then(|r| r.report.place), Some(point));
    assert_eq!(flat.changed[0].place, point);
    assert!(!flat.changed[0].in_force);
    assert_eq!(flat.instances[0].instance.place, point);
    let mut forged = flat.clone();
    forged.changed[0].in_force = true;
    assert!(slip_reduce::declared(&forged, &ownership).is_err());
    let mut nonflat = next;
    nonflat.changed[0].place = point;
    nonflat.changed[0].in_force = false;
    assert!(nonflat.validate().is_err());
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
    for source in ["both", "early", "late"] {
        let mut early = base.clone();
        let mut late = next.clone();
        late.subjects.insert(0, subject(d(3)));
        if source == "early" {
            late.rules.clear();
        }
        if source == "late" {
            early.rules.clear();
        }
        early.validate().unwrap();
        late.validate().unwrap();
        let flat = flatten(&early, &late, 2, &files).unwrap();
        check(Some(&early), &late, &flat).unwrap();
        assert_eq!(flat.rules, base.rules);
        assert_eq!(flat.subjects, [subject(d(3)), subject(d(7))]);
    }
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

/// Keep the byte experiment's RNG and its admission decisions untouched.
/// Every later pass has different witnesses, counters and claim keys.
pub(super) fn generate(set: &mut EditSet, trial: usize, previous: &MemFiles) {
    if set.files.is_empty() {
        return;
    }
    let who = d(set.round as u8);
    set.subjects.push(subject(who));
    set.unparsed.push(who);
    set.counters.push(Counter { name: "count".into(), value: set.round });
    if !set.edits.is_empty() {
        let e = &set.edits[trial % set.edits.len()];
        decorate(set, Place { file: e.file, lo: e.lo, hi: e.hi });
    }
    let index = (trial + set.round as usize) % set.files.len();
    let input = &set.files[index];
    let length = previous.0[&input.path].len() as u64;
    let lo = (trial as u64 / 3) % (length + 1);
    let hi = (lo + 1 + (trial as u64 % 5)).min(length);
    let file = index as u64;
    let p = Place { file, lo, hi };
    let admitted = !(trial as u64 + set.round).is_multiple_of(3);
    let insertion = trial.is_multiple_of(2);
    let (site, reason) = if insertion {
        let s = InsertSite { file, at: lo, side: Side::Before, rank: 1 };
        set.insertions.refusals.push(InsertRefusal {
            file,
            at: lo,
            side: s.side,
            rank: s.rank,
            cause: Cause::Contested,
            reason: Reason::None,
            subject: None,
            display: None,
            macro_site: None,
            other: Some(Place { file, lo: 0, hi: length }),
            other_insert: None,
            observers: 1,
            first: vec![who],
        });
        (PinSite::Insert(s), "contested")
    } else {
        set.refusals.push(Refusal {
            file: Some(file),
            lo,
            hi,
            cause: Cause::SiteRefused,
            reason: Reason::MacroBody,
            subject: None,
            display: None,
            macro_site: None,
            other: None,
            observers: 1,
            first: vec![who],
        });
        (PinSite::Range(p), "macro_body")
    };
    if insertion && !admitted {
        // Only WithGroup can name another insertion. It must remain in
        // the pass, because the validator forbids admitting that cause.
        let r = &mut set.insertions.refusals[0];
        r.cause = Cause::WithGroup;
        r.other = None;
        r.other_insert = Some(InsertSite { file, at: hi, side: Side::After, rank: 2 });
    } else {
        set.pins.push(PinEntry {
            site,
            pins: vec![],
            reasons: if insertion { vec![] } else { vec![Reason::MacroBody] },
        });
    }
    if admitted {
        set.residue.push(ResidueSite {
            path: input.path.clone(),
            lo,
            hi: if insertion { lo } else { hi },
            expected_entities: vec![who],
            reasons: vec![reason.into()],
            observers: vec![who],
        });
    }
    set.validate().expect("R5 generated pass");
}

/// For each T1 byte, the original interval responsible for it. A pure
/// deletion contributes no bytes. At EOF the right anchor is T0's size.
struct Labels {
    bytes: Vec<(u64, u64)>,
    eof: u64,
}
impl Labels {
    fn new(base: &EditSet, file: u64) -> Self {
        let mut bytes = Vec::new();
        let eof = base.files[file as usize].size;
        let mut at = 0;
        for e in base.edits.iter().filter(|e| e.file == file) {
            bytes.extend((at..e.lo).map(|b| (b, b + 1)));
            for piece in &e.pieces {
                let len = match piece {
                    Piece::Copy(p) => (p.hi - p.lo) as usize,
                    Piece::Literal(t)
                    | Piece::Spelled { text: t, .. }
                    | Piece::Identifier { text: t, .. }
                    | Piece::Dependent { text: t, .. } => t.len(),
                };
                bytes.extend(std::iter::repeat_n((e.lo, e.hi), len));
            }
            at = e.hi;
        }
        bytes.extend((at..eof).map(|b| (b, b + 1)));
        Self { bytes, eof }
    }
    fn interval(&self, lo: u64, hi: u64) -> (u64, u64) {
        let start = self.bytes.get(lo as usize).map_or(self.eof, |b| b.0);
        (start, if hi == lo { start } else { self.bytes[hi as usize - 1].1 })
    }
}

pub(super) fn empty_result(flat: &EditSet, empty: &EditSet) -> EditSet {
    let mut expected = flat.clone();
    expected.basis = empty.basis;
    expected.round = expected.round.max(empty.round);
    expected.unparsed.clone_from(&empty.unparsed);
    expected.counters.clone_from(&empty.counters);
    expected
}

fn union<T: Ord>(a: &mut Vec<T>, b: Vec<T>) {
    a.extend(b);
    a.sort();
    a.dedup();
}

/// Compare records by physical path. The original flat input is already in
/// T0; only the incoming set goes through the byte labels.
pub(super) fn check(base: Option<&EditSet>, set: &EditSet, flat: &EditSet) -> Result<(), String> {
    flat.validate().map_err(|e| format!("R5 invalid flat: {e:?}"))?;
    let mut expected = make_set(0, vec![], vec![], vec![]);
    expected.files.clone_from(&flat.files);
    expected.edits.clone_from(&flat.edits);
    expected.flat.clone_from(&flat.flat);
    expected = empty_result(&expected, set);
    let labels: BTreeMap<_, _> = base
        .into_iter()
        .flat_map(|b| {
            b.files.iter().enumerate().map(move |(i, f)| (&f.path, Labels::new(b, i as u64)))
        })
        .collect();
    for (pass, project) in base.map(|b| (b, false)).into_iter().chain([(set, true)]) {
        let map = |p: Place| -> Result<Place, String> {
            let path = &pass.files[p.file as usize].path;
            let file = flat.file_index(path).ok_or_else(|| format!("R5 missing {path:?}"))?;
            let (lo, hi) = if project && let Some(t) = labels.get(path) {
                t.interval(p.lo, p.hi)
            } else {
                (p.lo, p.hi)
            };
            Ok(Place { file, lo, hi })
        };
        let ins = |mut s: InsertSite| -> Result<InsertSite, String> {
            let p = map(Place { file: s.file, lo: s.at, hi: s.at })?;
            (s.file, s.at) = (p.file, p.lo);
            Ok(s)
        };
        expected.round = expected.round.max(pass.round);
        if expected.rules.is_empty() {
            expected.rules.clone_from(&pass.rules);
        }
        expected.subjects.extend(pass.subjects.iter().cloned());
        for mut row in pass.changed.iter().cloned() {
            row.place = map(row.place)?;
            let p = row.place;
            row.in_force =
                flat.edits.iter().any(|e| e.file == p.file && e.lo.max(p.lo) < e.hi.min(p.hi));
            expected.changed.push(row);
        }
        for mut row in pass.reports.iter().cloned() {
            row.report.place = row.report.place.map(map).transpose()?;
            expected.reports.push(row);
        }
        for mut row in pass.instances.iter().cloned() {
            row.instance.place = map(row.instance.place)?;
            expected.instances.push(row);
        }
        if pass.residue.is_empty() {
            continue;
        }
        for mut r in pass.refusals.iter().cloned() {
            let p = map(Place { file: r.file.unwrap(), lo: r.lo, hi: r.hi })?;
            (r.file, r.lo, r.hi) = (Some(p.file), p.lo, p.hi);
            r.other = r.other.map(map).transpose()?;
            expected.refusals.push(r);
        }
        for mut r in pass.insertions.refusals.iter().cloned() {
            let p = map(Place { file: r.file, lo: r.at, hi: r.at })?;
            (r.file, r.at) = (p.file, p.lo);
            r.other = r.other.map(map).transpose()?;
            assert!(r.other_insert.is_none(), "WithGroup is never admitted");
            expected.insertions.refusals.push(r);
        }
        for mut r in pass.pins.iter().cloned() {
            r.site = match r.site {
                PinSite::Range(p) => PinSite::Range(map(p)?),
                PinSite::Insert(i) => PinSite::Insert(ins(i)?),
            };
            expected.pins.push(r);
        }
        for mut r in pass.residue.iter().cloned() {
            let p = map(Place { file: pass.file_index(&r.path).unwrap(), lo: r.lo, hi: r.hi })?;
            (r.lo, r.hi) = (p.lo, p.hi);
            if let Some(a) = expected
                .residue
                .iter_mut()
                .find(|a| a.path == r.path && a.lo == r.lo && a.hi == r.hi)
            {
                union(&mut a.expected_entities, r.expected_entities);
                union(&mut a.observers, r.observers);
                union(&mut a.reasons, r.reasons);
            } else {
                expected.residue.push(r);
            }
        }
    }
    order_records(&mut expected, flat);
    if expected != *flat {
        return Err(format!("R5 records differ: expected {expected:?}, got {flat:?}"));
    }
    Ok(())
}

#[test]
fn m4_r5_generated_set_records() {
    for trial in 0..12 {
        exercise_records(trial as u64);
        let (files, base, mut next) = sample(false);
        next.reports.clear();
        next.changed.clear();
        next.instances.clear();
        let previous = MemFiles(apply_map(&base, &files));
        generate(&mut next, trial, &previous);
        let flat = flatten(&base, &next, 2, &files).unwrap();
        check(Some(&base), &next, &flat).unwrap();
    }
}

fn order_records(expected: &mut EditSet, flat: &EditSet) {
    expected.subjects.sort_by_key(|s| s.id);
    expected.subjects.dedup_by_key(|s| s.id);
    expected.changed.sort_by_key(|c| (c.key, c.place, c.reason.clone()));
    expected.changed.dedup_by_key(|c| (c.key, c.place, c.reason.clone()));
    expected.reports.sort_by(|a, b| a.report.cmp(&b.report));
    expected.reports.dedup_by(|a, b| a.report == b.report);
    expected.instances.retain(|row| {
        let p = row.instance.place;
        flat.edits.iter().any(|e| e.file == p.file && e.lo <= p.lo && p.hi <= e.hi)
            || expected
                .refusals
                .iter()
                .any(|r| r.file == Some(p.file) && (r.lo, r.hi) == (p.lo, p.hi))
    });
    expected.instances.sort_by(|a, b| a.instance.cmp(&b.instance));
    expected.instances.dedup_by(|a, b| a.instance == b.instance);
    expected.refusals.sort_by(Refusal::cmp_key);
    expected.refusals.dedup_by(|a, b| a.cmp_key(b).is_eq());
    expected.insertions.refusals.sort_by(InsertRefusal::cmp_key);
    expected.insertions.refusals.dedup_by(|a, b| a.cmp_key(b).is_eq());
    expected.pins.sort_by_key(|p| p.site);
    expected.pins.dedup_by_key(|p| p.site);
    expected.residue.sort_by(|a, b| (&a.path, a.lo, a.hi).cmp(&(&b.path, b.lo, b.hi)));
}

#[test]
fn m4_only_the_pass_keeps_its_outcomes() {
    use slip_model::edits::{Failure, FailureKind};
    use slip_model::editset::{Failed, UnresolvedReason};
    let files = MemFiles::from_pairs(&[(b"/a", b"abcd")]);
    let mut pass = make_set(
        1,
        vec![files.file_ref(b"/a")],
        vec![make_edit(0, 0, 1, vec![Piece::Literal(b"x".to_vec())])],
        vec![],
    );
    let site = InsertSite { file: 0, at: 1, side: Side::After, rank: 1 };
    pass.kept.push(Place { file: 0, lo: 1, hi: 2 });
    pass.unresolved.push(Place { file: 0, lo: 2, hi: 3 });
    pass.unresolved_reasons.push(UnresolvedReason {
        place: pass.unresolved[0],
        reason: Reason::OutcomeOnly,
        text: "dependent".into(),
        observers: 1,
        first: vec![d(11)],
    });
    pass.insertions.kept.push(site);
    pass.insertions.unresolved.push(InsertSite { at: 2, ..site });
    pass.failures.push(Failed {
        failure: Failure {
            kind: FailureKind::StepBudget,
            message: "steps".into(),
            place: None,
            rendered: String::new(),
            refusal: None,
        },
        observers: 1,
        first: vec![d(11)],
    });
    pass.validate().unwrap();
    let flat = settle_to_flat(&pass, 1, &files).unwrap();
    check(None, &pass, &flat).unwrap();
}

#[test]
fn m4_generator_makes_both_admission_classes_without_filtering_a_trial() {
    let (files, base, next) = sample(false);
    let previous = MemFiles(apply_map(&base, &files));
    for trial in 0..24 {
        let mut pass = next.clone();
        pass.reports.clear();
        pass.changed.clear();
        pass.instances.clear();
        generate(&mut pass, trial, &previous);
        assert_eq!(pass.residue.is_empty(), (trial + 2).is_multiple_of(3));
    }
}

#[test]
fn m4_flat_drops_raw_groups_and_disallows_unsettled_and_refused_sets() {
    use slip_model::edits::GroupMember;
    let files = MemFiles::from_pairs(&[(b"/g", b"a b c d")]);
    let mut pass = make_set(
        1,
        vec![files.file_ref(b"/g")],
        [0, 2, 4].map(|at| make_edit(0, at, at + 1, vec![Piece::Literal(b"x".to_vec())])).to_vec(),
        vec![make_insert(
            0,
            6,
            Side::Before,
            0,
            TokenRange { lo: 6, hi: 7 },
            vec![Piece::Literal(b"+".to_vec())],
        )],
    );
    pass.groups.push(vec![0, 1]);
    pass.insertions.groups.push(vec![GroupMember::Replace(2), GroupMember::Insert(0)]);
    pass.validate().unwrap();
    let flat = settle_to_flat(&pass, 1, &files).unwrap();
    check(None, &pass, &flat).unwrap();
    assert!(flat.groups.is_empty() && flat.insertions.groups.is_empty());
    // Put a section-5 marker on an otherwise valid, unsettled pass.
    pass.flat = Some(FlatSet {
        provenance: pass.edits.iter().map(|e| EditProvenance::from_edit(1, 0, e)).collect(),
        cancelled: vec![],
    });
    assert!(pass.validate().is_err());
    let mut refused = make_set(1, vec![], vec![], vec![]);
    refused.files.push(files.file_ref(b"/g"));
    refused.state = SetState::Refused;
    refused.refusals.push(record_controls::refusal(0, 0, 1));
    refused.validate().unwrap();
    refused.flat = Some(FlatSet { provenance: vec![], cancelled: vec![] });
    assert!(refused.validate().is_err());
}
