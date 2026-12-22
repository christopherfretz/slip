//! Round, record projection and cancellation controls for §8.7.
use crate::common::{self, edit, key_id, lit, set};
use slip_apply::flatten::{flatten, post_file_refs, settle_to_flat};
use slip_model::edits::{
    Instance, Piece, PinEntry, PinSite, Place, Reason, Report, Role, Severity, Side, Subject,
    TokenRange, tiers,
};
use slip_model::editset::{
    Cause, EditSet, Exempt, InsertEdit, InsertRefusal, InsertSite, Refusal, Reported, Seen,
};
use slip_model::overlay::ResidueSite;

fn exempt(k: u8, p: Place, in_force: bool) -> Exempt {
    Exempt {
        key: key_id(k),
        place: p,
        reason: b"changed".to_vec(),
        in_force,
        observers: 1,
        first: vec![key_id(k)],
    }
}

fn reported(k: u8, p: Place) -> Reported {
    Reported {
        report: Report {
            place: Some(p),
            severity: Severity::Note,
            message: b"m".to_vec(),
            attached: false,
        },
        observers: 1,
        first: vec![key_id(k)],
    }
}

pub(super) fn seen(k: u8, p: Place) -> Seen {
    Seen {
        instance: Instance {
            place: p,
            spec: Some(key_id(k)),
            display: "i".into(),
            subjects: vec![],
        },
        observers: 1,
        first: vec![key_id(k)],
    }
}

pub(super) fn refusal(file: u64, lo: u64, hi: u64) -> Refusal {
    Refusal {
        cause: Cause::SiteRefused,
        file: Some(file),
        lo,
        hi,
        reason: Reason::MacroBody,
        subject: None,
        display: None,
        macro_site: None,
        other: None,
        observers: 1,
        first: vec![key_id(2)],
    }
}

pub(super) fn residue(path: &[u8], lo: u64, hi: u64, reason: &str) -> ResidueSite {
    ResidueSite {
        path: path.to_vec(),
        lo,
        hi,
        expected_entities: vec![key_id(1)],
        reasons: vec![reason.to_owned()],
        observers: vec![key_id(2)],
    }
}

fn subject(id: u8, display: &str) -> Subject {
    Subject {
        id: key_id(id),
        rule: None,
        role: Role::Seed,
        of: vec![],
        flags: 0,
        display: display.into(),
    }
}

/// Design table, "Of the last pass": `round` is the maximum.
#[test]
fn wp464_round_is_the_maximum() {
    let (mut one, _, t0) = set(&[("/a", b"old")], vec![edit(0, 0, 3, vec![lit(b"new")])]);
    one.round = 5;
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    let (mut two, _, _) = set(&[("/a", b"new")], vec![edit(0, 0, 3, vec![lit(b"nnn")])]);
    two.files = post_file_refs(&f1, &t0).unwrap();
    two.round = 2;
    two.validate().unwrap();
    let out = flatten(&f1, &two, 2, &t0).unwrap();
    assert_eq!(out.round, 5, "round must be the maximum of the passes");
}

/// Design table, "Tables": an id present in both must be equal.
#[test]
fn wp464_conflicting_subject_is_invalid() {
    let (mut one, _, t0) = set(&[("/a", b"old")], vec![edit(0, 0, 3, vec![lit(b"new")])]);
    one.subjects.push(subject(7, "unit"));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    let (mut two, _, _) = set(&[("/a", b"new")], vec![edit(0, 0, 3, vec![lit(b"nnn")])]);
    two.files = post_file_refs(&f1, &t0).unwrap();
    two.round = 2;
    two.subjects.push(subject(7, "other"));
    two.validate().unwrap();
    let out = flatten(&f1, &two, 2, &t0);
    assert!(
        matches!(out,Err(slip_apply::ApplyError::Invalid(ref reason)) if reason.contains("conflicting definitions")),
        "{out:?}"
    );
}

/// Design table, "Image claims": `in_force` recomputed over F' edits.
/// A place that only touches an edit is not in force.
#[test]
fn wp464_in_force_is_an_open_overlap() {
    let (mut one, _, t0) = set(&[("/a", b"abcd")], vec![edit(0, 0, 2, vec![lit(b"QQ")])]);
    one.changed.push(exempt(4, Place { file: 0, lo: 2, hi: 3 }, false));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    f1.validate().unwrap();
    assert_eq!(f1.changed.len(), 1);
    assert!(!f1.changed[0].in_force, "a place touching an edit is not in force");
}

/// Design table, "Image claims": union by key, so an equal claim from two
/// passes is one record and the result stays valid.
#[test]
fn wp464_equal_claims_union_once() {
    let p = Place { file: 0, lo: 0, hi: 3 };
    let (mut one, _, t0) = set(&[("/a", b"old")], vec![edit(0, 0, 3, vec![lit(b"new")])]);
    one.changed.push(exempt(4, p, true));
    one.reports.push(reported(4, p));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    let (mut two, _, _) = set(&[("/a", b"new")], vec![edit(0, 0, 3, vec![lit(b"nnn")])]);
    two.files = post_file_refs(&f1, &t0).unwrap();
    two.round = 2;
    two.changed.push(exempt(4, p, true));
    two.reports.push(reported(4, p));
    two.validate().unwrap();
    let out = flatten(&f1, &two, 2, &t0).unwrap();
    assert_eq!(out.changed.len(), 1, "{:?}", out.changed);
    assert_eq!(out.reports.len(), 1, "{:?}", out.reports);
    out.validate().unwrap();
}

/// `/a` is named only by a refusal; `/b` holds an edit and a refusal site.
fn instance_pass(admitted: bool) -> (EditSet, common::Mem) {
    let (mut s, _, mem) = set(
        &[("/a", b"old"), ("/b", b"held tail")],
        vec![edit(0, 0, 3, vec![lit(b"new")]), edit(1, 0, 1, vec![lit(b"H")])],
    );
    s.edits.pop();
    s.refusals.push(refusal(1, 5, 9));
    s.instances.push(seen(6, Place { file: 1, lo: 5, hi: 9 }));
    if admitted {
        s.residue.push(residue(b"/b", 5, 9, "macro_body"));
    }
    s.validate().unwrap();
    (s, mem)
}

/// Design table, "Image claims": an instance is kept when its place equals
/// a carried refusal site, and goes with a refusal that is not carried.
#[test]
fn wp464_instance_follows_its_refusal() {
    let (admitted, t0) = instance_pass(true);
    let flat = settle_to_flat(&admitted, 1, &t0).unwrap();
    assert_eq!(flat.refusals.len(), 1);
    assert_eq!(flat.instances.len(), 1, "missing instance at an admitted refusal site");
    let (unadmitted, t0) = instance_pass(false);
    let flat = settle_to_flat(&unadmitted, 1, &t0).unwrap();
    assert!(flat.refusals.is_empty());
    assert!(flat.instances.is_empty(), "an instance outlives its dropped refusal");
}

/// File renumbering after a file disappears (design §4 table, the round-3
/// family): `/a` is named in pass 2 only by an unadmitted refusal, so it
/// leaves the flat set and every record in `/b` moves from index 1 to 0.
#[test]
fn wp464_records_follow_their_file_after_a_hole() {
    // Pass 1 has residue: a range refusal, an insertion refusal and pins
    // in `/b`, all admitted.
    let (mut one, _, t0) = set(
        &[("/a", b"old"), ("/b", b"held tail")],
        vec![edit(0, 0, 3, vec![lit(b"new")]), edit(1, 0, 1, vec![lit(b"H")])],
    );
    one.edits.clear();
    one.files.remove(0);
    one.refusals.push(refusal(0, 5, 9));
    one.residue.push(residue(b"/b", 5, 9, "macro_body"));
    one.insertions.refusals.push(InsertRefusal {
        file: 0,
        at: 0,
        side: Side::Before,
        rank: 1,
        cause: Cause::Contested,
        reason: Reason::None,
        subject: None,
        display: None,
        macro_site: None,
        other: Some(Place { file: 0, lo: 0, hi: 9 }),
        other_insert: None,
        observers: 1,
        first: vec![key_id(2)],
    });
    one.residue.push(residue(b"/b", 0, 0, "contested"));
    one.residue.sort_by_key(|r| (r.path.clone(), r.lo, r.hi));
    one.pins.push(PinEntry {
        site: PinSite::Insert(InsertSite { file: 0, at: 0, side: Side::Before, rank: 1 }),
        pins: vec![],
        reasons: vec![],
    });
    one.pins.push(PinEntry {
        site: PinSite::Range(Place { file: 0, lo: 5, hi: 9 }),
        pins: vec![],
        reasons: vec![Reason::MacroBody],
    });
    one.pins.sort_by_key(|p| p.site);
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    assert_eq!(f1.files.len(), 1);
    assert_eq!((f1.refusals.len(), f1.insertions.refusals.len(), f1.pins.len()), (1, 1, 2));
    // Pass 2 has no residue: a refusal in `/a`, an edit in `/b` with an
    // exemption, a report and an instance at it.
    let q = Place { file: 1, lo: 0, hi: 4 };
    let (mut two, _, _) = set(
        &[("/a", b"old"), ("/b", b"held tail")],
        vec![edit(0, 0, 3, vec![lit(b"new")]), edit(1, 0, 4, vec![lit(b"HELD")])],
    );
    two.edits.remove(0);
    two.round = 2;
    two.refusals.push(refusal(0, 0, 3));
    two.changed.push(exempt(4, q, true));
    two.reports.push(reported(4, q));
    two.instances.push(seen(4, q));
    two.validate().unwrap();
    let out = flatten(&f1, &two, 2, &t0).unwrap();
    let paths: Vec<_> = out.files.iter().map(|f| f.path.clone()).collect();
    assert_eq!(paths, vec![b"/b".to_vec()]);
    assert_eq!(out.changed.iter().map(|c| c.place.file).collect::<Vec<_>>(), vec![0]);
    assert_eq!(
        out.reports.iter().map(|r| r.report.place.unwrap().file).collect::<Vec<_>>(),
        vec![0]
    );
    assert_eq!(out.instances.iter().map(|s| s.instance.place.file).collect::<Vec<_>>(), vec![0]);
    assert_eq!(out.insertions.refusals.iter().map(|r| r.file).collect::<Vec<_>>(), vec![0]);
    let pin_files: Vec<_> = out
        .pins
        .iter()
        .map(|p| match &p.site {
            PinSite::Range(p) => p.file,
            PinSite::Insert(s) => s.file,
        })
        .collect();
    assert_eq!(pin_files, vec![0, 0]);
    out.validate().unwrap();
}

fn image(set: &EditSet, files: &common::Mem) -> Vec<u8> {
    let built = slip_apply::flatten::build_flat(set, files).unwrap();
    let f = &built.overlay.files[0];
    built.blobs.iter().find(|(d, _)| *d == f.post.content).unwrap().1.clone()
}

/// spec/edits.md §8.7: new cancelled records in file and range order.
/// Pass 1 inserts before `c` in `/a`; pass 2 deletes that inserted text
/// whole, and in `/0` (a blank, sorted first) adds an insertion whose only
/// copy, `b ` of `/a`, it deletes byte by byte.
fn cancelled_scenario() -> EditSet {
    let (mut one, _, t0) = set(
        &[("/0", b" "), ("/a", b"a b c")],
        vec![edit(0, 0, 1, vec![lit(b" ")]), edit(1, 0, 1, vec![lit(b"a")])],
    );
    one.edits.clear();
    one.files.remove(0);
    one.insertions.edits.push(InsertEdit {
        file: 0,
        at: 4,
        side: Side::Before,
        rank: 0,
        token: TokenRange { lo: 4, hi: 5 },
        pieces: vec![lit(b"x;")],
        subjects: vec![key_id(8)],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![key_id(8)],
    });
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    let t1 = image(&f1, &t0);
    let base = b"a b c";
    let p = (0..base.len()).take_while(|&i| t1[i] == base[i]).count() as u64;
    let k = (t1.len() - base.len()) as u64;
    let (mut two, _, _) = set(
        &[("/0", b" "), ("/a", t1.as_slice())],
        vec![
            edit(0, 0, 1, vec![lit(b" ")]),
            edit(1, 2, 3, vec![]),
            edit(1, 3, 4, vec![]),
            edit(1, p, p + k, vec![]),
        ],
    );
    two.edits.remove(0);
    two.round = 2;
    two.insertions.edits.push(InsertEdit {
        file: 0,
        at: 0,
        side: Side::Before,
        rank: 0,
        token: TokenRange { lo: 0, hi: 1 },
        pieces: vec![Piece::Copy(Place { file: 1, lo: 2, hi: 4 })],
        subjects: vec![key_id(9)],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![key_id(9)],
    });
    two.validate().unwrap();
    flatten(&f1, &two, 2, &t0).unwrap()
}

#[test]
fn wp464_new_cancelled_rows_in_range_order() {
    let out = cancelled_scenario();
    let cancelled = &out.flat.as_ref().unwrap().cancelled;
    let starts: Vec<_> = cancelled.iter().map(|r| (r.origins[0].file, r.origins[0].lo)).collect();
    assert_eq!(cancelled.len(), 2, "{cancelled:?}");
    let mut sorted = starts.clone();
    sorted.sort_unstable();
    assert_eq!(starts, sorted, "new cancelled rows are not in file and range order");
}

/// The same-pass cancellation check (formats/flat.rs `accounted_insertion`):
/// a replacement origin of the empty insertion's row must be a nonempty
/// range counted twice or properly inside another site of ITS OWN pass.
/// Vary the containing site by pass and by file in both directions.
#[test]
fn wp464_forged_same_pass_cancellations_are_rejected() {
    let out = cancelled_scenario();
    out.validate().unwrap();
    let row =
        out.flat.as_ref().unwrap().cancelled.iter().position(|r| r.origins[0].pass == 2).unwrap();
    let rep = out.flat.as_ref().unwrap().cancelled[row]
        .origins
        .iter()
        .position(|o| o.insertion.is_none())
        .unwrap();
    // (a) A point replacement inside a pass-2 range ([4,7) of the other row).
    let mut point = out.clone();
    {
        let o = &mut point.flat.as_mut().unwrap().cancelled[row].origins[rep];
        (o.file, o.lo, o.hi) = (1, 5, 5);
    }
    point.flat.as_mut().unwrap().cancelled[row].origins.sort();
    let a = point.validate();
    // (b) A range of pass 2 inside only a pass-1 site.
    let mut other_pass = out.clone();
    {
        let f = other_pass.flat.as_mut().unwrap();
        let o = &mut f.cancelled[row].origins[rep];
        (o.file, o.lo, o.hi) = (1, 10, 11);
        f.cancelled[row].origins.sort();
        let mut site = f.provenance[0].origins[0];
        (site.pass, site.file, site.lo, site.hi, site.insertion) = (1, 1, 9, 12, None);
        f.provenance[0].origins.push(site);
        f.provenance[0].origins.sort();
    }
    let b = other_pass.validate();
    // (c) The containing site must be in the replacement's file, whether
    // the other file sorts before or after it. Keep a valid witness too.
    for (replacement, witness) in [(1, 0), (0, 1), (1, 1)] {
        let mut candidate = other_pass.clone();
        let flat = candidate.flat.as_mut().unwrap();
        let origins = &mut flat.cancelled[row].origins;
        origins.iter_mut().find(|o| o.lo == 10).unwrap().file = replacement;
        origins.sort();
        let live = &mut flat.provenance[0];
        let site = live.origins.iter_mut().find(|s| s.lo == 9).unwrap();
        (site.pass, site.file) = (2, witness);
        live.origins.sort();
        assert_eq!(
            candidate.validate().is_ok(),
            replacement == witness,
            "replacement file {replacement}, witness file {witness}"
        );
    }
    assert!(a.is_err(), "a point replacement was accepted");
    assert!(b.is_err(), "a replacement inside another pass's site was accepted");
}

/// Design table, "Image claims": `in_force` recomputed over F' edits; a
/// projected point is never in force, even strictly inside a wider edit
/// (handback, candidate 9). Pass 2 claims a byte of pass 1's inserted text
/// (projects to the point 3); pass 3 rewrites the whole file around it.
#[test]
fn wp464_point_claim_inside_a_wider_edit_is_not_in_force() {
    let (mut one, _, t0) = set(&[("/a", b"ab cd")], vec![edit(0, 0, 1, vec![lit(b"a")])]);
    one.edits.clear();
    one.insertions.edits.push(InsertEdit {
        file: 0,
        at: 3,
        side: Side::Before,
        rank: 0,
        token: TokenRange { lo: 3, hi: 5 },
        pieces: vec![lit(b"x;")],
        subjects: vec![key_id(8)],
        tiers: tiers::T0,
        macro_site: None,
        notes: vec![],
        observers: 1,
        votes: 1,
        first: vec![key_id(8)],
    });
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    let t1 = image(&f1, &t0);
    let base = b"ab cd";
    let p = (0..base.len()).take_while(|&i| t1[i] == base[i]).count() as u64;
    let k = (t1.len() - base.len()) as u64;
    let (mut two, _, _) = set(&[("/a", t1.as_slice())], vec![edit(0, p, p + k, vec![lit(b"y;")])]);
    two.round = 2;
    two.changed.push(exempt(4, Place { file: 0, lo: p, hi: p + 1 }, true));
    two.validate().unwrap();
    let f2 = flatten(&f1, &two, 2, &t0).unwrap();
    assert_eq!(
        f2.changed.iter().map(|c| (c.place, c.in_force)).collect::<Vec<_>>(),
        vec![(Place { file: 0, lo: 3, hi: 3 }, false)]
    );
    let t2 = image(&f2, &t0);
    let (mut three, _, _) =
        set(&[("/a", t2.as_slice())], vec![edit(0, 0, t2.len() as u64, vec![lit(b"zz")])]);
    three.round = 3;
    three.validate().unwrap();
    let f3 = flatten(&f2, &three, 3, &t0);
    let f3 = f3.unwrap();
    assert_eq!(
        f3.changed.iter().map(|c| (c.place, c.in_force)).collect::<Vec<_>>(),
        vec![(Place { file: 0, lo: 3, hi: 3 }, false)]
    );
    f3.validate().unwrap();
}

/// Pass 1 claims `/a` [2,4) and edits only `/b` [0,10).
#[test]
fn wp464_claim_is_not_in_force_through_an_edit_of_another_file() {
    let (mut one, _, t0) = set(
        &[("/a", b"abcdefgh"), ("/b", b"0123456789")],
        vec![edit(0, 6, 7, vec![lit(b"g")]), edit(1, 0, 10, vec![lit(b"X")])],
    );
    one.edits.remove(0);
    one.changed.push(exempt(4, Place { file: 0, lo: 2, hi: 4 }, false));
    one.validate().unwrap();
    let f1 = settle_to_flat(&one, 1, &t0).unwrap();
    f1.validate().unwrap();
    let a = f1.files.iter().position(|f| f.path == b"/a").unwrap() as u64;
    let c: Vec<_> = f1.changed.iter().map(|c| (c.place, c.in_force)).collect();
    assert_eq!(c, vec![(Place { file: a, lo: 2, hi: 4 }, false)], "settle_to_flat");
}

#[test]
fn wp464_refusal_cannot_keep_an_instance_in_another_file() {
    for (kept, path) in [(0, b"/a"), (1, b"/b")] {
        let (mut one, _, files) = set(
            &[("/a", b"abcd"), ("/b", b"abcd")],
            vec![edit(0, 0, 1, vec![lit(b"x")]), edit(1, 0, 1, vec![lit(b"x")])],
        );
        one.refusals.push(refusal(kept, 2, 4));
        one.residue.push(residue(path, 2, 4, "macro_body"));
        one.validate().unwrap();
        let base = settle_to_flat(&one, 1, &files).unwrap();
        let mut next = one;
        next.files = post_file_refs(&base, &files).unwrap();
        next.edits = vec![edit(kept, 0, 1, vec![lit(b"y")])];
        next.round = 2;
        next.residue.clear();
        next.refusals = vec![refusal(0, 2, 4), refusal(1, 2, 4)];
        next.instances.push(seen(7, Place { file: 1 - kept, lo: 2, hi: 4 }));
        next.validate().unwrap();
        let flat = flatten(&base, &next, 2, &files).unwrap();
        assert_eq!(flat.refusals, [refusal(kept, 2, 4)]);
        assert!(flat.instances.is_empty());
    }
}

#[path = "file_keys.rs"]
mod file_keys;
