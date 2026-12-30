//! A rename's places that no build compiles, in a closed world
//! (`spec/edits.md` §8.4, WP-947). The plan is every build there is, so the
//! run's readers decide: each classed the places it did not claim from its
//! own preprocessing record (`slip_model::uncovered`), and here the classes
//! of all readers of a file are joined. Each is left and listed. With
//! `--write-unjudged` (WP-962) a place that every reader dropped with a
//! written argument is edited too, marked unjudged. The image is verified
//! whole as always, which is the check of the classes. Not part of the
//! trusted base.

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
    /// The places no claim covers, by `(lo, hi)`.
    places: BTreeMap<(u64, u64), Place>,
    /// A reader received the name here for something no claim is about.
    received: bool,
    /// Device and inode, of a file with more than one name.
    id: Option<(u64, u64)>,
}

/// What the readers of a file say of one place in it.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    /// How many of them classed it.
    classed: u64,
    /// How many say `dropped_argument`.
    dropped: u64,
    /// One says `made_operand`.
    made: bool,
    /// One received it.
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
    /// Reads the round's map shards, one at a time: the places of rename
    /// `line` of a batch, 0 for the one rename.
    pub(crate) fn read(
        store: &Store,
        plan_id: &Digest,
        plan: &Plan,
        round: u64,
        selected: &[usize],
        transform: &Transform,
        line: usize,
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
                    id: shared_id(&f.path),
                });
                e.readers += 1;
                if e.first.len() < FIRST_MAX {
                    e.first.push(shard.observer);
                }
                if e.seen.as_ref() != Some(f) {
                    e.seen = None;
                }
            }
            for u in shard.line(line).map_or(&[][..], |(_, uncovered)| uncovered) {
                // The format checks that `input` is one of `inputs`; the
                // worker writes places of owned files alone.
                let path = usize::try_from(u.input).ok().and_then(|k| inputs.get(k));
                let Some(file) = path.and_then(|f| out.files.get_mut(&f.path)) else { continue };
                let place = file.places.entry((u.lo, u.hi)).or_default();
                place.classed += 1;
                match u.class {
                    UncoveredClass::DroppedArgument => place.dropped += 1,
                    UncoveredClass::MadeOperand => place.made = true,
                    UncoveredClass::Received => {
                        place.received = true;
                        file.received = true;
                    }
                    UncoveredClass::Other => {}
                }
            }
        }
        Ok(out)
    }

    /// The class bit ([`residue_reasons::CLASSES`]) of a place over all
    /// readers of its file, under every path the run read it by; 0 when one
    /// of them did not class it. `received` stands over everything.
    fn class(&self, file: &[u8], lo: u64, hi: u64) -> u64 {
        let mut all = Place::default();
        let mut readers = 0;
        for f in self.same_file(file) {
            // Offsets of other bytes say nothing of this place.
            if f.seen.is_none() {
                return 0;
            }
            let p = f.places.get(&(lo, hi)).copied().unwrap_or_default();
            readers += f.readers;
            all.classed += p.classed;
            all.dropped += p.dropped;
            all.made |= p.made;
            all.received |= p.received;
        }
        if all.received {
            residue_reasons::RECEIVED
        } else if readers == 0 || all.classed != readers {
            0
        } else if all.made {
            residue_reasons::MADE_OPERAND
        } else if all.dropped == readers {
            residue_reasons::DROPPED_ARGUMENT
        } else {
            residue_reasons::OTHER
        }
    }

    /// The files read that are `file` by identity (device and inode): the
    /// residue lists a file with two names under one of them (§8.4).
    fn same_file(&self, file: &[u8]) -> Vec<&File> {
        match shared_id(file) {
            None => self.files.get(file).into_iter().collect(),
            id => self.files.values().filter(|f| f.id == id).collect(),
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

    /// For `--write-unjudged`: `set` with an unjudged edit at each place of class
    /// `dropped_argument` whose file has no recorded name of that spelling
    /// for anything but the renamed entity: no kept, unresolved or refused
    /// range, and none a reader received that no claim is about. `None`
    /// when there is no such place.
    /// `earlier`: the sets of the earlier renames of a batch, whose edited
    /// places are theirs.
    pub(crate) fn unjudged(
        &self,
        set: &EditSet,
        transform: &Transform,
        earlier: &[EditSet],
    ) -> Option<EditSet> {
        let new_name = &transform.rename.as_ref()?.new_name;
        // A rename makes sets of plain edits, indivisible: another kind is
        // not touched.
        let plain = set.insertions.is_empty()
            && set.groups.is_empty()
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
            if f.received || !f.places.values().any(|p| p.dropped == f.readers) {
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
                    || super::batch::is_edited(earlier, path, lo, hi)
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
        for (path, mut e) in added {
            e.file = out.file_index(path)?;
            out.edits.push(e);
        }
        out.edits.sort_by_key(|e| (e.file, e.lo, e.hi));
        Some(out)
    }
}

/// The device and inode of a file with more than one name.
fn shared_id(path: &[u8]) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(std::ffi::OsStr::from_bytes(path)).ok()?;
    (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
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
/// everywhere. So does a place in a file some reader read that a reader
/// received, or that not every reader classed: a compiler may read it.
pub(crate) fn only_uncompiled(result: &TransformResult, set: &EditSet) -> bool {
    use residue_reasons::{DROPPED_ARGUMENT, MADE_OPERAND, OTHER};
    result.tally.unparsed == 0
        && !set.has_refusals()
        && result.unwitnessed_patterns.is_empty()
        && result.residue.iter().all(|r| {
            r.is_label()
                || match r.category {
                    Category::NotCompiled => {
                        r.reasons & (DROPPED_ARGUMENT | MADE_OPERAND | OTHER) != 0
                    }
                    Category::NotPlanned => true,
                    Category::Dependent | Category::Mention => false,
                }
        })
}
