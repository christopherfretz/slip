//! A batch of renames (`spec/landed/edits/WP-1005.md`): the unjudged edits of
//! each, and what the run says of each line of its file. The judgment is of
//! the one image and knows no line; what is said here changes no state and no
//! status.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::ffi::OsStrExt as _;

use slip_exec::store::Store;
use slip_model::edits::{Edits, Place};
use slip_model::editset::{Cause, EditSet, SetState, share_byte};
use slip_model::result::{Residue, residue_reasons};
use slip_model::transform::{Rename, Transform};
use slip_model::{Digest, Plan, Status};
use slip_verify::run::Report;

use super::CommandError;
use super::lines::{printable, shown_path};
use super::store::map_shard_of_round;
use super::unjudged::Places;

/// The sets of a batch with the unjudged edits of each rename, as one after
/// the other would write them: a place that an earlier one edits is not in a
/// later one's way, and is not its own. `None` when there is none.
pub(crate) fn unjudged(
    places: &[Places],
    lines: &[Transform],
    sets: &[EditSet],
) -> Option<Vec<EditSet>> {
    if sets.iter().any(|s| s.state != SetState::Accepted) {
        return None;
    }
    let mut out: Vec<EditSet> = Vec::with_capacity(sets.len());
    let mut some = false;
    for ((places, line), set) in places.iter().zip(lines).zip(sets) {
        let edited = |set: &EditSet, p: &Place| {
            let path = &set.files[p.file as usize].path;
            is_edited(&out, path, p.lo, p.hi)
        };
        let mut own = set.clone();
        own.kept.retain(|p| !edited(set, p));
        own.unresolved.retain(|p| !edited(set, p));
        let with = places.unjudged(&own, line, &out);
        some |= with.is_some();
        // The places that stay are the set's: the join drops what another
        // rename edits.
        out.push(with.unwrap_or_else(|| set.clone()));
    }
    some.then_some(out)
}

/// Whether one of `sets` edits a byte of `[lo, hi)` of the file at `path`.
pub(crate) fn is_edited(sets: &[EditSet], path: &[u8], lo: u64, hi: u64) -> bool {
    sets.iter().any(|s| {
        s.file_index(path)
            .is_some_and(|k| s.edits_of(k).iter().any(|e| share_byte((e.lo, e.hi), (lo, hi))))
    })
}

/// A rename of the batch and what the run says of it.
#[derive(Debug)]
struct Line {
    /// Its line in the file.
    number: usize,
    rename: Rename,
    renamed: usize,
    written: usize,
    left: usize,
    accepted: usize,
    refused: usize,
    /// The words of the single form for why it was refused.
    causes: BTreeSet<&'static str>,
}

/// What the run says of the lines, made before anything is written.
#[derive(Debug)]
pub(crate) struct Lines {
    renames: Vec<Line>,
    /// Each refused reader: its main file, why, and the numbers of the lines
    /// that it holds.
    readers: Vec<(Vec<u8>, &'static str, Vec<usize>)>,
    /// The readers were judged: the edit set was not refused.
    judged: bool,
    scanned: bool,
}

/// What [`Lines::of`] is made from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Run<'a> {
    pub store: &'a Store,
    pub plan_id: &'a Digest,
    pub plan: &'a Plan,
    pub round: u64,
    pub selected: &'a [usize],
    pub transform: &'a Transform,
    /// The number of each rename's line in the file.
    pub numbers: &'a [usize],
    /// The edit set of each rename.
    pub sets: &'a [EditSet],
    /// The joined set.
    pub set: &'a EditSet,
    pub residue: &'a [Residue],
    pub scanned: bool,
    pub report: Option<&'a Report>,
}

impl Lines {
    pub(crate) fn of(r: &Run<'_>) -> Result<Lines, CommandError> {
        let mut lines: Vec<Line> = r
            .transform
            .batch
            .iter()
            .zip(r.numbers)
            .zip(r.sets)
            .map(|((rename, &number), set)| Line {
                number,
                rename: rename.clone(),
                renamed: set.edits.iter().filter(|e| !e.is_unjudged()).count(),
                written: set.edits.iter().filter(|e| e.is_unjudged()).count(),
                left: 0,
                accepted: 0,
                refused: 0,
                causes: refused_causes(set, r.set),
            })
            .collect();
        left_places(&mut lines, r.residue)?;
        let judged = r.set.state == SetState::Accepted;
        let states: BTreeMap<Digest, &'static str> =
            r.report.map(|x| x.refused_readers().into_iter().collect()).unwrap_or_default();
        let mut readers = Vec::new();
        for &i in r.selected {
            let o = &r.plan.observers[i];
            let shard = map_shard_of_round(r.store, r.plan_id, r.round, o)?;
            if shard.outcome.status != Status::Ok {
                readers.push((o.main.path.clone(), "unparsed", Vec::new()));
                continue;
            }
            let inputs = shard.inputs.as_deref().unwrap_or(&[]);
            let holds = |k: usize| {
                let names = |e: &Edits| !e.subjects.is_empty();
                shard.line(k).is_some_and(|(e, _)| names(e))
                    || inputs.iter().any(|f| {
                        let set = &r.sets[k];
                        set.file_index(&f.path).is_some_and(|x| !set.edits_of(x).is_empty())
                    })
            };
            let held: Vec<usize> = (0..lines.len()).filter(|&k| holds(k)).collect();
            let state = states.get(&o.id).copied();
            if let Some(why) = state {
                let numbers = held.iter().map(|&k| lines[k].number).collect();
                readers.push((o.main.path.clone(), why, numbers));
            }
            for k in held {
                let line = &mut lines[k];
                match state {
                    Some(why) => {
                        line.causes.insert(why);
                        line.refused += 1;
                    }
                    None if !judged && !line.causes.is_empty() => line.refused += 1,
                    None => line.accepted += 1,
                }
            }
        }
        Ok(Lines { renames: lines, readers, judged, scanned: r.scanned })
    }

    /// The last lines of the log: the places of each rename, each refused
    /// reader with its lines, and one line for each rename.
    pub(crate) fn write(&self, relative_to: Option<&[u8]>, out: &mut dyn Write) {
        if self.scanned {
            for l in &self.renames {
                let _ = writeln!(
                    out,
                    "line {}: renamed {} places; {} written unjudged; {} left",
                    l.number, l.renamed, l.written, l.left
                );
            }
        }
        for (main, why, lines) in &self.readers {
            let _ = write!(out, "refused reader ");
            let _ = out.write_all(shown_path(main, relative_to));
            let numbers: Vec<String> = lines.iter().map(ToString::to_string).collect();
            let of = if numbers.is_empty() { "none".to_owned() } else { numbers.join(", ") };
            let _ = writeln!(out, ": {why}; lines {of}");
        }
        if !self.judged {
            let _ = writeln!(
                out,
                "the edits were refused before any reader was judged: `accepted` below is of the \
                 edits of the rename alone"
            );
        }
        for l in &self.renames {
            let target: Vec<String> = l.rename.target.iter().map(|p| printable(p)).collect();
            let causes: Vec<&str> = l.causes.iter().copied().collect();
            let why =
                if causes.is_empty() { String::new() } else { format!(": {}", causes.join(", ")) };
            let _ = writeln!(
                out,
                "rename {} {} -> {}: accepted in {} readers, refused in {}{why}",
                l.number,
                target.join("::"),
                printable(&l.rename.new_name),
                l.accepted,
                l.refused
            );
        }
    }
}

/// Why the edits of a rename were refused: its own set's causes, or that it
/// cannot stand beside another one of the batch.
fn refused_causes(own: &EditSet, joined: &EditSet) -> BTreeSet<&'static str> {
    if own.state == SetState::Refused {
        return own.refusals.iter().map(|r| r.cause.name()).collect();
    }
    let mut out = BTreeSet::new();
    if joined.state == SetState::Accepted {
        return out;
    }
    let one = std::slice::from_ref(own);
    let at = |file: u64, lo, hi| is_edited(one, &joined.files[file as usize].path, lo, hi);
    for r in &joined.refusals {
        let of_both = match (r.cause, r.file) {
            (Cause::Contested, Some(file)) => {
                at(file, r.lo, r.hi) || r.other.is_some_and(|p| at(p.file, p.lo, p.hi))
            }
            (Cause::RuleConflict, _) => true,
            _ => false,
        };
        if of_both {
            out.insert(r.cause.name());
        }
    }
    out
}

/// Counts the places left by the name that they spell. A name that two
/// renames share is left by both.
fn left_places(lines: &mut [Line], residue: &[Residue]) -> Result<(), CommandError> {
    let mut read: BTreeMap<&[u8], Vec<u8>> = BTreeMap::new();
    for r in residue.iter().filter(|r| !r.is_label() && r.reasons & residue_reasons::UNJUDGED == 0)
    {
        if !read.contains_key(r.file.as_slice()) {
            let path = std::path::Path::new(std::ffi::OsStr::from_bytes(&r.file));
            let bytes = std::fs::read(path)
                .map_err(|e| CommandError::Input(format!("{}: {e}", path.display())))?;
            read.insert(&r.file, bytes);
        }
        let range = |x: u64| usize::try_from(x).unwrap_or(usize::MAX);
        let name = read[r.file.as_slice()].get(range(r.lo)..range(r.hi));
        for l in lines.iter_mut() {
            if l.rename.target.last().map(Vec::as_slice) == name {
                l.left += 1;
            }
        }
    }
    Ok(())
}
