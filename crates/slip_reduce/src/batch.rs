//! One edit set of the edit sets of a batch of renames
//! (`spec/landed/edits/WP-1005.md` §3). Each rename is reduced alone, from
//! its own claims, as a single rename is; here the results are joined.
//!
//! Nothing is accepted here that a rename alone did not accept: a refusal of
//! one is a refusal of the whole, and two renames that change one byte, or
//! whose rules say two things of one key, are refused. What the joined edits
//! make is judged as one image.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::edits::{KeyId, Place, Reason, Severity, Subject};
use slip_model::editset::{
    Cause, EditSet, PinSite, Refusal, SetState, UnresolvedReason, share_byte,
};
use slip_model::{Counter, FileRef};

use crate::declared::{conflicts, table_of, union_of};

/// The first of two edits that share a byte, as places of the joined set.
type Clash = (Place, Place);

/// Joins the edit sets of the renames of one batch, in its order. They are of
/// one round and one request, and all have plain edits (no insertion, no
/// atomic group, no residue).
///
/// # Errors
///
/// The sets are not of one round and request, one is not plain, or two name
/// one file with different bytes: the file changed while the command ran.
pub fn merge(sets: &[EditSet]) -> Result<EditSet, String> {
    let first = sets.first().ok_or("a batch without a rename")?;
    for s in sets {
        if (s.plan, s.round, s.transform) != (first.plan, first.round, first.transform) {
            return Err("the edit sets of a batch are of one round and one request".to_owned());
        }
        let plain = s.insertions.is_empty()
            && s.groups.is_empty()
            && s.residue.is_empty()
            && s.failures.is_empty()
            && s.flat.is_none();
        if !plain {
            return Err("a rename of a batch has an edit set that is not of plain edits".to_owned());
        }
    }
    let mut out = first.clone();
    out.files = files(sets)?;
    let mut parts: Vec<EditSet> = sets.to_vec();
    for p in &mut parts {
        let to: Vec<u64> =
            p.files.iter().map(|f| out.file_index(&f.path).unwrap_or_default()).collect();
        each_file(p, &mut |f| *f = to[*f as usize]);
    }

    let rules: BTreeSet<_> = parts.iter().flat_map(union_of).collect();
    let all: BTreeSet<_> = parts.iter().flat_map(|p| p.rules.iter().cloned()).collect();
    out.rules = table_of(&all);
    let mut refusals: Vec<Refusal> = parts.iter().flat_map(|p| p.refusals.clone()).collect();
    if conflicts(&rules) {
        refusals.push(alone(Cause::RuleConflict));
    }
    out.edits = parts.iter().flat_map(|p| p.edits.clone()).collect();
    out.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
    let clashes = clashes(&parts);
    refusals.extend(clashes.iter().map(|(a, b)| Refusal {
        file: Some(a.file),
        lo: a.lo,
        hi: a.hi,
        other: Some(*b),
        ..alone(Cause::Contested)
    }));
    let refused = parts.iter().any(|p| p.state == SetState::Refused)
        || conflicts(&rules)
        || !clashes.is_empty();
    // `no_edit` says that nothing else explains the refusal.
    if refusals.iter().any(|r| r.cause != Cause::NoEdit && !r.cause.is_of_site()) {
        refusals.retain(|r| r.cause != Cause::NoEdit);
    }
    refusals.sort_by(Refusal::cmp_key);
    refusals.dedup_by(|a, b| a.cmp_key(b).is_eq());
    out.refusals = refusals;
    out.state = if refused { SetState::Refused } else { SetState::Accepted };

    // What one rename must leave or cannot decide, another may change: the
    // two are then of one spelling, and the edit is the other's own.
    let edited = |own: usize, p: &Place| {
        parts.iter().enumerate().any(|(i, s)| {
            i != own && s.edits_of(p.file).iter().any(|e| share_byte((e.lo, e.hi), (p.lo, p.hi)))
        })
    };
    let left = |of: &dyn Fn(&EditSet) -> Vec<Place>| -> Vec<Place> {
        let places = parts
            .iter()
            .enumerate()
            .flat_map(|(i, s)| of(s).into_iter().filter(move |p| !edited(i, p)));
        places.collect::<BTreeSet<_>>().into_iter().collect()
    };
    out.kept = left(&|s| s.kept.clone());
    out.unresolved = left(&|s| s.unresolved.clone());
    out.unresolved_reasons = reasons(&parts, &out.unresolved);
    out.subjects = subjects(&parts);
    // An entry that no edit of its own rename meets exempts nothing, and
    // another rename's edit gives it no force.
    out.changed =
        parts.iter().flat_map(|p| p.changed.iter().filter(|c| c.in_force).cloned()).collect();
    out.changed.sort_by(|a, b| (a.key, a.place, &a.reason).cmp(&(b.key, b.place, &b.reason)));
    out.changed.dedup_by(|a, b| (a.key, a.place, &a.reason) == (b.key, b.place, &b.reason));
    out.reports = parts.iter().flat_map(|p| p.reports.clone()).collect();
    out.reports.sort_by(|a, b| a.report.cmp(&b.report));
    out.reports.dedup_by(|a, b| a.report == b.report);
    out.instances = parts.iter().flat_map(|p| p.instances.clone()).collect();
    out.instances.sort_by(|a, b| a.instance.cmp(&b.instance));
    out.instances.dedup_by(|a, b| a.instance == b.instance);
    out.pins = parts.iter().flat_map(|p| p.pins.clone()).collect();
    out.pins.sort_by_key(|p| p.site);
    out.pins.dedup_by_key(|p| p.site);
    if refused {
        out.edits.clear();
        for c in &mut out.changed {
            c.in_force = false;
        }
        let sites: BTreeSet<_> =
            out.refusals.iter().filter_map(|r| Some((r.file?, r.lo, r.hi))).collect();
        out.instances.retain(|s| {
            let p = &s.instance.place;
            sites.contains(&(p.file, p.lo, p.hi))
        });
    }
    name_files(&mut out);
    out.counters = counters(&parts, &out);
    out.validate().map_err(|why| format!("the edit set of the batch: {why}"))?;
    Ok(out)
}

/// The reasons at the places that are still `unresolved` (sorted).
fn reasons(parts: &[EditSet], unresolved: &[Place]) -> Vec<UnresolvedReason> {
    let mut out: Vec<_> = parts
        .iter()
        .flat_map(|p| p.unresolved_reasons.clone())
        .filter(|r| unresolved.binary_search(&r.place).is_ok())
        .collect();
    out.sort_by(|a, b| (&a.place, a.reason, &a.text).cmp(&(&b.place, b.reason, &b.text)));
    out.dedup_by(|a, b| (&a.place, a.reason, &a.text) == (&b.place, b.reason, &b.text));
    out
}

fn alone(cause: Cause) -> Refusal {
    Refusal {
        cause,
        file: None,
        lo: 0,
        hi: 0,
        reason: Reason::None,
        subject: None,
        display: None,
        macro_site: None,
        other: None,
        observers: 0,
        first: Vec::new(),
    }
}

fn files(sets: &[EditSet]) -> Result<Vec<FileRef>, String> {
    let mut files = BTreeMap::<&[u8], &FileRef>::new();
    for f in sets.iter().flat_map(|s| &s.files) {
        if *files.entry(&f.path).or_insert(f) != f {
            let path = String::from_utf8_lossy(&f.path);
            return Err(format!("{path}: two renames of the batch saw different bytes"));
        }
    }
    Ok(files.into_values().cloned().collect())
}

/// Every file index of a plain set.
fn each_file(set: &mut EditSet, at: &mut dyn FnMut(&mut u64)) {
    for e in &mut set.edits {
        at(&mut e.file);
        for p in &mut e.pieces {
            if let slip_model::edits::Piece::Copy(c) = p {
                at(&mut c.file);
            }
        }
    }
    set.changed.iter_mut().for_each(|c| at(&mut c.place.file));
    set.kept.iter_mut().chain(&mut set.unresolved).for_each(|p| at(&mut p.file));
    set.unresolved_reasons.iter_mut().for_each(|r| at(&mut r.place.file));
    for r in &mut set.refusals {
        r.file.iter_mut().for_each(&mut *at);
        r.other.iter_mut().for_each(|p| at(&mut p.file));
    }
    set.reports.iter_mut().filter_map(|r| r.report.place.as_mut()).for_each(|p| at(&mut p.file));
    set.instances.iter_mut().for_each(|s| at(&mut s.instance.place.file));
    for p in &mut set.pins {
        match &mut p.site {
            PinSite::Range(place) => at(&mut place.file),
            PinSite::Insert(site) => at(&mut site.file),
        }
    }
}

/// Keeps the files that a record names (`spec/edits.md` §6).
fn name_files(set: &mut EditSet) {
    let mut named = BTreeSet::new();
    each_file(set, &mut |f| {
        named.insert(*f);
    });
    let to: BTreeMap<u64, u64> = named.iter().copied().zip(0..).collect();
    each_file(set, &mut |f| *f = to[f]);
    let mut index = 0;
    set.files.retain(|_| {
        index += 1;
        named.contains(&(index - 1))
    });
}

/// By id; of two records of one entity, the one that a rename changes.
fn subjects(parts: &[EditSet]) -> Vec<Subject> {
    let mut by_id = BTreeMap::<KeyId, &Subject>::new();
    for s in parts.iter().flat_map(|p| &p.subjects) {
        let known = by_id.entry(s.id).or_insert(s);
        if known.rule.is_none() && s.rule.is_some() {
            *known = s;
        }
    }
    by_id.into_values().cloned().collect()
}

/// The edits of one rename that share a byte with one of another.
fn clashes(parts: &[EditSet]) -> Vec<Clash> {
    let place = |e: &slip_model::editset::Edit| Place { file: e.file, lo: e.lo, hi: e.hi };
    let mut all: Vec<(Place, usize)> = parts
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.edits.iter().map(move |e| (place(e), i)))
        .collect();
    all.sort_unstable();
    let mut out = Vec::new();
    for (k, (a, line)) in all.iter().enumerate() {
        let near = all[k + 1..].iter().take_while(|(b, _)| b.file == a.file && b.lo < a.hi);
        out.extend(near.filter(|(_, other)| other != line).map(|(b, _)| (*a, *b)));
    }
    out
}

/// §6.3 over the batch: what each rename counted, added; what is of the
/// round, or of the joined edits, as it is.
fn counters(parts: &[EditSet], set: &EditSet) -> Vec<Counter> {
    let mut by_name = BTreeMap::<&str, u64>::new();
    for c in parts.iter().flat_map(|p| &p.counters) {
        let of_round = c.name.starts_with("reduce.peak")
            || c.name.contains("max")
            || matches!(
                c.name.as_str(),
                "reduce.shards" | "reduce.unparsed" | "reduce.failed_runs"
            );
        let n = by_name.entry(&c.name).or_default();
        *n = if of_round { (*n).max(c.value) } else { n.saturating_add(c.value) };
    }
    let count = |n: usize| n as u64;
    let of = |s: Severity| count(set.reports.iter().filter(|r| r.report.severity == s).count());
    let edited: BTreeSet<u64> = set.edits.iter().map(|e| e.file).collect();
    let refused = u64::from(set.state == SetState::Refused);
    for (name, value) in [
        ("reduce.groups", 1),
        ("reduce.groups.rejected", refused),
        ("reduce.edits", count(set.edits.len())),
        ("reduce.edits.shared", count(set.edits.iter().filter(|e| e.observers > 1).count())),
        (
            "reduce.edits.max_observers",
            set.edits.iter().map(|e| e.observers).max().unwrap_or_default(),
        ),
        ("reduce.files", count(edited.len())),
        ("reduce.reports.note", of(Severity::Note)),
        ("reduce.reports.review", of(Severity::Review)),
        ("reduce.reports.error", of(Severity::Error)),
        ("reduce.changed", count(set.changed.len())),
        ("reduce.changed.in_force", count(set.changed.iter().filter(|c| c.in_force).count())),
    ] {
        by_name.insert(name, value);
    }
    by_name.into_iter().map(|(name, value)| Counter { name: name.to_owned(), value }).collect()
}
