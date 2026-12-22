//! R1. Follow labels on bytes and seams, independent of how a copy was
//! represented. The settler supplies the line-mode span and inline flags.
//! Neither the output origins nor the production contributor fold is used
//! to decide which sources belong in a destination.
use super::*;
use slip_apply::flatten::{RootFacts, settled_roots};
use slip_model::editset::{InsertionOrigin, ProvenanceSite};
use slip_model::landings::{Layout, layout};
use std::collections::BTreeSet;

#[derive(Default)]
struct Labels {
    bytes: Vec<Option<usize>>,
    seams: Vec<(u64, usize)>,
    ranges: Vec<(usize, u64, u64)>,
}

impl Labels {
    fn new(before: &Layout<'_>, file: usize) -> Self {
        let mut labels = Self::default();
        let mut cursor = 0;
        for &i in &before.children[before.root(file)] {
            let e = before.edit(i);
            labels.bytes.extend(std::iter::repeat_n(None, (e.lo - cursor) as usize));
            let lo = labels.bytes.len() as u64;
            if before.lengths[i] == 0 {
                labels.seams.push((lo, i));
            }
            labels.bytes.extend(std::iter::repeat_n(Some(i), before.lengths[i] as usize));
            labels.ranges.push((i, lo, labels.bytes.len() as u64));
            cursor = e.hi;
        }
        labels
            .bytes
            .extend(std::iter::repeat_n(None, (before.set.files[file].size - cursor) as usize));
        labels
    }

    fn take(&self, lo: u64, hi: u64, taken: &mut BTreeSet<usize>) {
        taken.extend(self.bytes[lo as usize..hi as usize].iter().flatten().copied());
        for &(at, index) in &self.seams {
            if lo < at && at < hi {
                taken.insert(index);
            }
        }
    }

    // Project the output pre-range forward to the preceding image. A
    // zero-width member belongs to the row at either endpoint.
    fn footprint(&self, base: &EditSet, dest: &Edit) -> (u64, u64) {
        let mut left = dest.lo;
        let mut right = dest.hi;
        for &(i, lo, hi) in &self.ranges {
            let row = &base.edits[i];
            let advance = |x: u64| x - (row.hi - row.lo) + (hi - lo);
            if row.hi <= dest.lo && row.lo < dest.lo {
                left = advance(left);
            }
            if row.hi <= dest.hi {
                right = advance(right);
            }
        }
        (left, right)
    }
}

#[derive(Default)]
struct Fold {
    row: EditProvenance,
    first: Vec<Digest>,
    votes: u64,
    observers: u64,
}

impl Fold {
    fn add(&mut self, row: &EditProvenance, first: &[Digest], observers: u64, votes: u64) {
        self.row.origins.extend_from_slice(&row.origins);
        self.row.subjects.extend_from_slice(&row.subjects);
        self.row.tiers |= row.tiers;
        self.row.macro_sites.extend_from_slice(&row.macro_sites);
        self.row.notes.extend_from_slice(&row.notes);
        for &id in first {
            if !self.first.contains(&id) {
                self.first.push(id);
            }
        }
        self.observers = self.observers.max(observers);
        self.votes = self.votes.max(votes).max(observers);
    }

    fn finish(mut self, edit: Option<&Edit>) -> Result<EditProvenance, String> {
        fn union<T: Ord>(values: &mut Vec<T>) {
            values.sort();
            values.dedup();
        }
        union(&mut self.row.origins);
        union(&mut self.row.subjects);
        union(&mut self.row.macro_sites);
        union(&mut self.row.notes);
        if let Some(e) = edit {
            self.first.truncate(FIRST_MAX.min(self.observers as usize));
            if e.subjects != self.row.subjects
                || e.tiers != self.row.tiers
                || e.macro_site.as_ref() != self.row.macro_sites.first()
                || e.notes != self.row.notes[..FIRST_MAX.min(self.row.notes.len())]
                || e.first != self.first
                || e.observers != self.observers
                || e.votes != self.votes
            {
                return Err(format!(
                    "R1 edit fields {e:?} expected {:?}, first {:?}, observers {}, votes {}",
                    self.row, self.first, self.observers, self.votes
                ));
            }
        }
        Ok(self.row)
    }
}

struct Oracle<'a> {
    base: &'a EditSet,
    pass: Layout<'a>,
    labels: BTreeMap<&'a [u8], Labels>,
    prior: Vec<EditProvenance>,
    files: Vec<u64>,
}

impl Oracle<'_> {
    fn site(&self, node: usize, inline: &BTreeMap<usize, bool>) -> ProvenanceSite {
        let (file, lo, hi, insertion) = if node < self.pass.edits() {
            let e = self.pass.edit(node);
            (e.file, e.lo, e.hi, None)
        } else {
            let e = self.pass.insert_edit(node);
            (
                e.file,
                e.at,
                e.at,
                Some(InsertionOrigin {
                    at: e.at,
                    token: e.token,
                    side: e.side,
                    rank: e.rank,
                    inline: inline[&node],
                }),
            )
        };
        ProvenanceSite {
            pass: self.pass.set.round,
            file: self.files[file as usize],
            lo,
            hi,
            rung: 0,
            insertion,
        }
    }

    fn prior(&self, i: usize, fold: &mut Fold) {
        let e = &self.base.edits[i];
        fold.add(&self.prior[i], &e.first, e.observers, e.votes);
    }

    fn own(&self, node: usize, inline: &BTreeMap<usize, bool>, fold: &mut Fold) {
        let (subjects, tiers, site, notes, first, observers, votes) = if node < self.pass.edits() {
            let e = self.pass.edit(node);
            (&e.subjects, e.tiers, &e.macro_site, &e.notes, &e.first, e.observers, e.votes)
        } else {
            let e = self.pass.insert_edit(node);
            (&e.subjects, e.tiers, &e.macro_site, &e.notes, &e.first, e.observers, e.votes)
        };
        fold.add(
            &EditProvenance {
                origins: vec![self.site(node, inline)],
                subjects: subjects.clone(),
                tiers,
                macro_sites: site.iter().cloned().collect(),
                notes: notes.clone(),
            },
            first,
            observers,
            votes,
        );
    }

    fn node(&self, node: usize, inline: &BTreeMap<usize, bool>, fold: &mut Fold) {
        self.own(node, inline, fold);
        let mut taken = BTreeSet::new();
        let mut children = BTreeSet::new();
        for ci in self.pass.copy_indices_of(node) {
            let copy = &self.pass.copies[ci];
            let labels = self.labels.get(self.pass.set.files[copy.file].path.as_slice());
            let mut start = copy.lo;
            for &i in self.pass.carried(copy) {
                let e = self.pass.edit(i);
                if let Some(l) = labels {
                    l.take(start, e.lo, &mut taken);
                }
                start = e.hi;
                children.insert(i);
            }
            if let Some(l) = labels {
                l.take(start, copy.hi, &mut taken);
            }
            children.extend(&self.pass.carried_inserts[ci]);
        }
        for i in taken {
            self.prior(i, fold);
        }
        let mut children: Vec<_> = children.into_iter().collect();
        children.sort_by_key(|&n| self.site(n, inline));
        for i in children {
            self.node(i, inline, fold);
        }
    }

    fn roots(
        &self,
        roots: &[RootFacts],
        select: impl Fn(usize, u64, u64, &slip_model::overlay::OverlaySpan) -> bool,
        fold: &mut Fold,
    ) {
        let mut visits = Vec::new();
        for (span, nodes, inline) in roots {
            for &i in nodes {
                let (a, b) = if i < self.pass.edits() {
                    let e = self.pass.edit(i);
                    (e.lo, e.hi)
                } else {
                    (span.pre_lo, span.pre_hi)
                };
                if select(i, a, b, span) {
                    visits.push((self.site(i, inline), i, inline));
                }
            }
        }
        visits.sort_by_key(|v| v.0);
        for (_, i, inline) in visits {
            self.node(i, inline, fold);
        }
    }
}

// Every source byte of an empty copy must have been removed. Label it
// with the outermost *properly* contained replacement at that byte. Walk
// that replacement's own pieces too. An enclosing edit at the source's
// home, an equal-range edit, and a neighbouring deletion cannot qualify.
// This deliberately does not use the production carried-node traversal.
fn removals(pass: &Layout<'_>, node: usize, owners: &mut BTreeSet<usize>) -> Result<(), String> {
    for piece in pass.pieces_of(node) {
        let Piece::Copy(c) = piece else { return Err("R1 missing nonempty insertion".into()) };
        for pos in c.lo..c.hi {
            let (owner, _) = pass
                .set
                .edits
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.file == c.file
                        && c.lo <= e.lo
                        && e.hi <= c.hi
                        && (e.lo, e.hi) != (c.lo, c.hi)
                        && e.lo <= pos
                        && pos < e.hi
                })
                .max_by_key(|(_, e)| e.hi - e.lo)
                .ok_or_else(|| format!("R1 missing source byte {c:?} at {pos}"))?;
            if owners.insert(owner) {
                removals(pass, owner, owners)?;
            }
        }
    }
    Ok(())
}

fn cancellations(
    oracle: &Oracle<'_>,
    roots: &[Vec<RootFacts>],
    previous: &MemFiles,
) -> Result<Vec<(u64, u64, EditProvenance)>, String> {
    let mut rows = Vec::new();
    for (file, nodes) in oracle.pass.root_inserts.iter().enumerate() {
        for &node in nodes {
            if roots[file].iter().any(|(_, emitted, _)| emitted.contains(&node)) {
                continue;
            }
            let mut owners = BTreeSet::new();
            removals(&oracle.pass, node, &mut owners)?;
            let fallback;
            let inline = if let Some((_, _, inline)) = roots[file].first() {
                inline
            } else {
                // An insertion can be a file's only operation, and
                // settle to nothing without even a separator.
                fallback = slip_apply::flatten::settled_inline(oracle.pass.set, previous, file)
                    .map_err(|e| format!("R1 inline: {e:?}"))?;
                &fallback
            };
            let mut fold = Fold::default();
            oracle.own(node, inline, &mut fold);
            for owner in owners {
                oracle.own(owner, inline, &mut fold);
            }
            let insert = oracle.pass.insert_edit(node);
            rows.push((oracle.files[file], insert.at, fold.finish(None)?));
        }
    }
    Ok(rows)
}

pub(super) fn check(
    base: &EditSet,
    set: &EditSet,
    flat: &EditSet,
    previous: &MemFiles,
) -> Result<(), String> {
    let before = layout(base).unwrap();
    let labels = base
        .files
        .iter()
        .enumerate()
        .map(|(f, file)| (file.path.as_slice(), Labels::new(&before, f)))
        .collect();
    let remap: Vec<_> =
        base.files.iter().map(|f| flat.file_index(&f.path).unwrap_or(u64::MAX)).collect();
    let section = base.flat.as_ref().unwrap();
    let oracle = Oracle {
        base,
        labels,
        pass: slip_model::landings::layout_for_settle(set).unwrap(),
        prior: section.provenance.iter().map(|r| r.remap_files(&remap)).collect(),
        files: set.files.iter().map(|f| flat.file_index(&f.path).unwrap_or(u64::MAX)).collect(),
    };
    let roots = settled_roots(set, previous).map_err(|e| format!("R1 settling: {e:?}"))?;
    let roots_for =
        |path: &[u8]| set.file_index(path).map_or(&[][..], |f| roots[f as usize].as_slice());
    let mut cancelled: Vec<_> = section.cancelled.iter().map(|r| r.remap_files(&remap)).collect();
    let mut erased = BTreeSet::new();
    let mut added = Vec::new();
    for (&path, labels) in &oracle.labels {
        let raw = roots_for(path);
        let replacing = set.file_index(path).map_or(&[][..], |file| {
            oracle.pass.children[oracle.pass.root(file as usize)].as_slice()
        });
        for &(i, lo, hi) in &labels.ranges {
            let e = &base.edits[i];
            if e.lo == e.hi
                && (lo..hi).all(|b| {
                    replacing.iter().any(|&n| {
                        let r = oracle.pass.edit(n);
                        r.lo <= b && b < r.hi
                    })
                })
            {
                erased.insert(i);
                let mut fold = Fold::default();
                oracle.prior(i, &mut fold);
                oracle.roots(
                    raw,
                    |n, a, b, _| n < oracle.pass.edits() && a < hi && lo < b,
                    &mut fold,
                );
                added.push((remap[e.file as usize], lo, fold.finish(None)?));
            }
        }
    }
    added.extend(cancellations(&oracle, &roots, previous)?);
    added.sort_by_key(|(file, at, _)| (*file, *at));
    cancelled.extend(added.into_iter().map(|(_, _, row)| row));
    let out = flat.flat.as_ref().unwrap();
    if out.cancelled != cancelled {
        return Err(format!("R1 cancelled {:?}, expected {cancelled:?}", out.cancelled));
    }
    let final_layout = layout(flat).unwrap();
    let mut cursors = vec![(0, 0); flat.files.len()];
    for (index, (dest, row)) in flat.edits.iter().zip(&out.provenance).enumerate() {
        let (pre, post) = &mut cursors[dest.file as usize];
        let left = *post + (dest.lo - *pre);
        let right = left + final_layout.lengths[index];
        (*pre, *post) = (dest.hi, right);
        let mut fold = Fold::default();
        let path = flat.files[dest.file as usize].path.as_slice();
        let mut range = (dest.lo, dest.hi);
        if let Some(labels) = oracle.labels.get(path) {
            range = labels.footprint(base, dest);
            for &(i, _, _) in &labels.ranges {
                let e = &base.edits[i];
                if dest.lo <= e.lo && e.hi <= dest.hi && !erased.contains(&i) {
                    oracle.prior(i, &mut fold);
                }
            }
        }
        // A point at a deletion seam can lie on the boundary of two
        // destination ranges. Its settled bytes belong to only one.
        oracle.roots(
            roots_for(path),
            |_, a, b, s| {
                range.0 <= a
                    && b <= range.1
                    && (a != b || (left <= s.post_lo && s.post_hi <= right))
            },
            &mut fold,
        );
        let expected = fold.finish(Some(dest))?;
        if *row != expected {
            return Err(format!(
                "R1 at {path:?} {}..{} has {row:?}, expected {expected:?}",
                dest.lo, dest.hi
            ));
        }
    }
    Ok(())
}
