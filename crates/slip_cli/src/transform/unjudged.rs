//! A rename's places that no build compiles, in a closed world
//! (`spec/edits.md` §8.4, WP-947). The plan is every build there is, so the
//! run's readers decide: each classed the places it did not claim from its
//! own preprocessing record (`slip_model::uncovered`), and here the classes
//! of all readers of a file are joined. A place that every reader dropped
//! with a written argument is edited too, marked unjudged; every other one
//! is left and listed. The image is verified whole as always, which is the
//! check of the classes. Not part of the trusted base.

use std::collections::BTreeMap;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;

use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::{Piece, UNJUDGED_NOTE, tiers};
use slip_model::editset::{Edit, EditSet, FIRST_MAX, SetState};
use slip_model::result::{Category, Residue, TransformResult, residue_reasons};
use slip_model::transform::Transform;
use slip_model::uncovered::UncoveredClass;
use slip_model::{Digest, FileRef, Plan, Status};

use super::check::derived_declared;
use super::store::{DiskFiles, map_shard_of_round};
use super::{CommandError, store_error};

/// What the readers of one owned file say.
#[derive(Debug)]
struct File {
    /// As every reader saw it; `None` when two saw different bytes.
    seen: Option<FileRef>,
    readers: u64,
    /// The first readers, in plan order.
    first: Vec<Digest>,
    /// A place no claim covers by `(lo, hi)`: how many readers say
    /// `dropped_argument`, and whether one says `made_operand`.
    places: BTreeMap<(u64, u64), (u64, bool)>,
    /// A reader received the name here for something no claim is about.
    received: bool,
}

/// What every reader of the round says of the places no claim covers.
#[derive(Debug, Default)]
pub struct Places {
    files: BTreeMap<Vec<u8>, File>,
    /// Every selected observer has an `ok` shard.
    whole: bool,
}

impl Places {
    /// Reads the round's map shards, one at a time.
    pub(crate) fn read(
        store: &Store,
        plan_id: &Digest,
        plan: &Plan,
        round: u64,
        selected: &[usize],
        transform: &Transform,
    ) -> Result<Places, CommandError> {
        let mut out = Places { files: BTreeMap::new(), whole: true };
        for &i in selected {
            let shard = map_shard_of_round(store, plan_id, round, &plan.observers[i])?;
            if shard.outcome.status != Status::Ok {
                out.whole = false;
                continue;
            }
            let inputs = shard.inputs.as_deref().unwrap_or(&[]);
            for f in inputs.iter().filter(|f| transform.ownership.is_owned(&f.path)) {
                let e = out.files.entry(f.path.clone()).or_insert_with(|| File {
                    seen: Some(f.clone()),
                    readers: 0,
                    first: Vec::new(),
                    places: BTreeMap::new(),
                    received: false,
                });
                e.readers += 1;
                if e.first.len() < FIRST_MAX {
                    e.first.push(shard.observer);
                }
                if e.seen.as_ref() != Some(f) {
                    e.seen = None;
                }
            }
            for u in shard.uncovered.as_deref().unwrap_or(&[]) {
                // The format checks that `input` is one of `inputs`; the
                // worker writes places of owned files alone.
                let path = usize::try_from(u.input).ok().and_then(|k| inputs.get(k));
                let Some(file) = path.and_then(|f| out.files.get_mut(&f.path)) else { continue };
                let place = file.places.entry((u.lo, u.hi)).or_default();
                match u.class {
                    UncoveredClass::DroppedArgument => place.0 += 1,
                    UncoveredClass::MadeOperand => place.1 = true,
                    UncoveredClass::Received => file.received = true,
                    UncoveredClass::Other => {}
                }
            }
        }
        Ok(out)
    }

    /// The class bit ([`residue_reasons::CLASSES`]) of a place over all
    /// readers of its file; 0: no reader classed it.
    fn class(&self, file: &[u8], lo: u64, hi: u64) -> u64 {
        let Some(f) = self.files.get(file) else { return 0 };
        match f.places.get(&(lo, hi)) {
            None => 0,
            Some((_, true)) => residue_reasons::MADE_OPERAND,
            Some(&(dropped, _)) if dropped == f.readers => residue_reasons::DROPPED_ARGUMENT,
            Some(_) => residue_reasons::OTHER,
        }
    }

    /// Gives each `not_compiled` place of `residue` its class.
    pub(crate) fn classify(&self, residue: &mut [Residue]) {
        for r in residue.iter_mut() {
            if r.category == Category::NotCompiled && r.reasons == 0 {
                r.reasons = self.class(&r.file, r.lo, r.hi);
            }
        }
    }

    /// `set` with an unjudged edit at each place of class
    /// `dropped_argument` whose file has no recorded name of that spelling
    /// for anything but the renamed entity: no kept, unresolved or refused
    /// range, and none a reader received that no claim is about. `None`
    /// when there is no such place.
    pub(crate) fn unjudged(&self, set: &EditSet, transform: &Transform) -> Option<EditSet> {
        let new_name = &transform.rename.as_ref()?.new_name;
        // A rename makes sets of plain edits; another kind is not touched.
        let plain = set.insertions.is_empty()
            && set.pins.is_empty()
            && set.residue.is_empty()
            && set.flat.is_none()
            && set.failures.is_empty()
            && !set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Copy(_))));
        if set.state != SetState::Accepted || !self.whole || !plain {
            return None;
        }
        let mut added: Vec<(&[u8], Edit)> = Vec::new();
        for (path, f) in &self.files {
            let Some(seen) = &f.seen else { continue };
            if f.received || !f.places.values().any(|p| p.0 == f.readers) {
                continue;
            }
            let index = set.file_index(path);
            let other = index.is_some_and(|k| {
                set.files[k as usize] != *seen
                    || set.kept.iter().chain(&set.unresolved).any(|p| p.file == k)
                    || set.refusals.iter().any(|r| r.file == Some(k))
            });
            // Another name of the file may have readers of its own.
            let one_name =
                std::fs::metadata(std::ffi::OsStr::from_bytes(path)).is_ok_and(|m| m.nlink() == 1);
            if other || !one_name {
                continue;
            }
            for &(lo, hi) in f.places.keys() {
                let meets = |a: u64, b: u64| a < hi && lo < b;
                if self.class(path, lo, hi) != residue_reasons::DROPPED_ARGUMENT
                    || set.edits.iter().any(|e| Some(e.file) == index && meets(e.lo, e.hi))
                    || set
                        .changed
                        .iter()
                        .any(|c| Some(c.place.file) == index && meets(c.place.lo, c.place.hi))
                {
                    continue;
                }
                added.push((
                    path,
                    Edit {
                        file: 0,
                        lo,
                        hi,
                        pieces: vec![Piece::Literal(new_name.clone())],
                        subjects: Vec::new(),
                        tiers: tiers::T1,
                        macro_site: None,
                        notes: vec![UNJUDGED_NOTE.to_vec()],
                        observers: f.readers,
                        votes: f.readers,
                        first: f.first.clone(),
                    },
                ));
            }
        }
        if added.is_empty() {
            return None;
        }
        let mut out = set.clone();
        let mut files: BTreeMap<&[u8], &FileRef> =
            set.files.iter().map(|f| (f.path.as_slice(), f)).collect();
        for (path, _) in &added {
            if let Some(seen) = &self.files[*path].seen {
                files.entry(path).or_insert(seen);
            }
        }
        out.files = files.into_values().cloned().collect();
        refile(&mut out, set);
        let old = out.edits.len();
        for (path, mut e) in added {
            e.file = out.file_index(path)?;
            out.edits.push(e);
        }
        // The groups name edits by index.
        let mut order: Vec<usize> = (0..out.edits.len()).collect();
        order.sort_by_key(|&i| (out.edits[i].file, out.edits[i].lo, out.edits[i].hi));
        let mut moved = vec![0u64; order.len()];
        for (to, &from) in order.iter().enumerate() {
            moved[from] = to as u64;
        }
        out.edits = order.iter().map(|&i| out.edits[i].clone()).collect();
        for m in out.groups.iter_mut().flatten() {
            debug_assert!((*m as usize) < old, "a group names an edit of the set");
            *m = moved[*m as usize];
        }
        out.groups.sort();
        Some(out)
    }
}

/// Points every place of `out`, a copy of `from` with more `files`, to its
/// file there. Both lists are by path, so no order of the set changes.
fn refile(out: &mut EditSet, from: &EditSet) {
    let to: Vec<u64> =
        from.files.iter().map(|f| out.file_index(&f.path).unwrap_or_default()).collect();
    let at = |f: &mut u64| *f = to[*f as usize];
    out.edits.iter_mut().for_each(|e| at(&mut e.file));
    out.changed.iter_mut().for_each(|c| at(&mut c.place.file));
    out.kept.iter_mut().chain(&mut out.unresolved).for_each(|p| at(&mut p.file));
    out.unresolved_reasons.iter_mut().for_each(|r| at(&mut r.place.file));
    for r in &mut out.refusals {
        r.file.iter_mut().for_each(at);
        r.other.iter_mut().for_each(|p| at(&mut p.file));
    }
    out.reports.iter_mut().filter_map(|r| r.report.place.as_mut()).for_each(|p| at(&mut p.file));
    out.instances.iter_mut().for_each(|s| at(&mut s.instance.place.file));
}

/// Publishes `set` and its declared changes, as `reduce_round` does the set
/// it was made from.
pub(crate) fn publish(
    store: &Store,
    set: EditSet,
    transform: &Transform,
) -> Result<super::reduce::Reduced, CommandError> {
    let broken = |why: String| CommandError::Input(format!("internal error: the edit set: {why}"));
    set.validate().map_err(broken)?;
    slip_apply::one_name_per_file(&set, &DiskFiles).map_err(|e| broken(format!("{e:?}")))?;
    let id = store
        .publish_object(Object::EditSet, &set.to_bytes())
        .map_err(|e| store_error(store, &e))?;
    let declared: Option<(Digest, Declared)> = derived_declared(store, &set, transform)?;
    Ok((id, set, declared))
}

/// Whether a run over every build there is, with this result, may write
/// without `--allow-residue` (§8.4): the only thing in the way is text no
/// build compiles, all of it listed. An observer without a parse, a refusal,
/// a pattern without a witness and a `dependent` place need the option as
/// everywhere.
pub(crate) fn only_uncompiled(result: &TransformResult, set: &EditSet) -> bool {
    result.tally.unparsed == 0
        && !set.has_refusals()
        && result.unwitnessed_patterns.is_empty()
        && result.residue.iter().all(|r| {
            r.is_label() || matches!(r.category, Category::NotCompiled | Category::NotPlanned)
        })
}
