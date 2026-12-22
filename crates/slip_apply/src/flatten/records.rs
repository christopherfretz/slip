//! M4 records (§8.7). Membership is the only input from composition.
//! Contributors depend on copy geometry, never on piece representation.
use super::{Members, RootPostSpan, TranslatedEs, map_layout_err, remap_place};
use crate::ApplyError;
use slip_model::edits::{PinSite, Place};
use slip_model::editset::{
    Edit, EditProvenance, EditSet, FIRST_MAX, FlatSet, InsertRefusal, Refusal, SetInsertions,
    SetState,
};
use slip_model::landings::{Layout, layout};
use slip_model::{Digest, FileRef};
use std::collections::{BTreeMap, BTreeSet};

/// R6's algebraic unit is not a standalone accepted EDTS. Check every
/// field before supplying an empty layout in its place.
pub(super) fn is_empty_step(set: &EditSet) -> bool {
    if !set.files.is_empty() {
        return false;
    }
    let mut unit = EditSet::original_image(set.plan, set.transform);
    unit.flat = None;
    unit.round = set.round;
    unit.basis = set.basis;
    *set == unit
}

pub(super) struct Context<'a> {
    pub base: &'a EditSet,
    pub raw: &'a Layout<'a>,
    pub pass: u64,
    pub edit_rungs: &'a [u64],
    pub insert_rungs: &'a [u64],
    pub base_files: &'a [u64],
    pub pass_files: &'a [u64],
    pub spans: &'a [Vec<RootPostSpan>],
    pub inline: &'a [BTreeMap<usize, bool>],
}

#[derive(Default)]
struct Fold {
    row: EditProvenance,
    observers: u64,
    votes: u64,
    first: Vec<Digest>,
}

impl Fold {
    fn add(&mut self, row: &EditProvenance, observers: u64, votes: u64, first: &[Digest]) {
        self.row.merge(row);
        self.observers = self.observers.max(observers);
        self.votes = self.votes.max(votes).max(self.observers);
        for id in first {
            if self.first.len() == FIRST_MAX {
                break;
            }
            if !self.first.contains(id) {
                self.first.push(*id);
            }
        }
    }

    fn edit(mut self, root: TranslatedEs) -> (Edit, EditProvenance) {
        self.first.truncate(self.observers as usize);
        let edit = Edit {
            file: root.file,
            lo: root.lo,
            hi: root.hi,
            pieces: root.pieces,
            subjects: self.row.subjects.clone(),
            tiers: self.row.tiers,
            macro_site: self.row.macro_sites.first().cloned(),
            notes: self.row.notes.iter().take(FIRST_MAX).cloned().collect(),
            observers: self.observers,
            votes: self.votes,
            first: self.first,
        };
        (edit, self.row)
    }
}

/// A deletion is taken at an interior seam by the very same predicate
/// that takes a row writing bytes. Empty segments take nothing.
fn take(spans: &[RootPostSpan], lo: u64, hi: u64, rows: &mut BTreeSet<usize>) {
    if lo >= hi {
        return;
    }
    let start = spans.partition_point(|r| r.post_hi <= lo);
    for r in spans[start..].iter().take_while(|r| r.post_lo < hi) {
        rows.insert(r.edit_idx);
    }
}

impl Context<'_> {
    fn earlier(&self, i: usize, fold: &mut Fold) {
        let e = &self.base.edits[i];
        let row = &self.base.flat.as_ref().expect("validated history").provenance[i];
        fold.add(&row.remap_files(self.base_files), e.observers, e.votes, &e.first);
    }

    fn own(&self, node: usize, file: usize) -> EditProvenance {
        let row = if node < self.raw.edits() {
            EditProvenance::from_edit(self.pass, self.edit_rungs[node], self.raw.edit(node))
        } else {
            let inline = self.inline[file].get(&node).copied().unwrap_or(false);
            EditProvenance::from_insert_edit(
                self.pass,
                self.insert_rungs[node - self.raw.edits()],
                self.raw.insert_edit(node),
                inline,
            )
        };
        row.remap_files(self.pass_files)
    }

    /// The copy segments are its source minus the replacements it
    /// carries. Those replacements contribute their own copies instead.
    fn inherited(&self, node: usize) -> Members {
        let mut rows = BTreeSet::new();
        let mut children = BTreeSet::new();
        for ci in self.raw.copy_indices_of(node) {
            let copy = &self.raw.copies[ci];
            let spans = &self.spans[self.pass_files[copy.file] as usize];
            let mut lo = copy.lo;
            for &i in self.raw.carried(copy) {
                let e = self.raw.edit(i);
                take(spans, lo, e.lo, &mut rows);
                children.insert(i);
                lo = e.hi;
            }
            take(spans, lo, copy.hi, &mut rows);
            children.extend(&self.raw.carried_inserts[ci]);
        }
        Members { earlier: rows.into_iter().collect(), nodes: children.into_iter().collect() }
    }

    /// Visit each node once, with its inherited rows immediately after
    /// it. The explicit stack bounds traversal even for deep copy chains.
    fn fold(&self, file: usize, members: &Members) -> Fold {
        let mut fold = Fold::default();
        let mut seen = BTreeSet::new();
        let mut stack = Vec::new();
        let append = |stack: &mut Vec<(usize, EditProvenance)>, nodes: &[usize]| {
            let start = stack.len();
            stack.extend(nodes.iter().map(|&i| (i, self.own(i, file))));
            stack[start..].sort_by_key(|(_, row)| std::cmp::Reverse(row.origins[0]));
        };
        for &i in &members.earlier {
            self.earlier(i, &mut fold);
        }
        append(&mut stack, &members.nodes);
        while let Some((i, row)) = stack.pop() {
            if !seen.insert(i) {
                continue;
            }
            if i < self.raw.edits() {
                let e = self.raw.edit(i);
                fold.add(&row, e.observers, e.votes, &e.first);
            } else {
                let e = self.raw.insert_edit(i);
                fold.add(&row, e.observers, e.votes, &e.first);
            }
            let inherited = self.inherited(i);
            for i in inherited.earlier {
                self.earlier(i, &mut fold);
            }
            append(&mut stack, &inherited.nodes);
        }
        fold
    }

    /// Replacement is tested per insertion-only member. A settled span
    /// can include neighbouring edits that replaced none of its bytes.
    fn cancellations(&self, empty: Vec<usize>) -> (BTreeSet<usize>, Vec<EditProvenance>) {
        let mut history: Vec<_> = self
            .base
            .flat
            .as_ref()
            .expect("validated history")
            .cancelled
            .iter()
            .map(|r| r.remap_files(self.base_files))
            .collect();
        let mut erased = BTreeSet::new();
        let mut added = Vec::new();
        for (f, &file) in self.pass_files.iter().enumerate() {
            let roots = &self.raw.children[self.raw.root(f)];
            for r in &self.spans[file as usize] {
                if r.pre_lo != r.pre_hi {
                    continue;
                }
                let mut end = r.post_lo;
                let start = roots.partition_point(|&i| self.raw.edit(i).hi <= end);
                let mut nodes = Vec::new();
                for &i in &roots[start..] {
                    let edit = self.raw.edit(i);
                    if edit.lo > end || end >= r.post_hi {
                        break;
                    }
                    end = edit.hi;
                    nodes.push(i);
                }
                if end >= r.post_hi {
                    erased.insert(r.edit_idx);
                    let members = Members { earlier: vec![r.edit_idx], nodes };
                    added.push((file, r.post_lo, self.fold(file as usize, &members).row));
                }
            }
        }
        for node in empty {
            let ins = self.raw.insert_edit(node);
            let file = self.pass_files[ins.file as usize];
            let members = Members { earlier: vec![], nodes: vec![node] };
            added.push((file, ins.at, self.fold(file as usize, &members).row));
        }
        added.sort_by_key(|(file, lo, _)| (*file, *lo));
        history.extend(added.into_iter().map(|(_, _, row)| row));
        (erased, history)
    }

    pub(super) fn assemble(
        &self,
        next: &EditSet,
        files: Vec<FileRef>,
        roots: Vec<TranslatedEs>,
        empty: Vec<usize>,
    ) -> Result<EditSet, ApplyError> {
        let (erased, cancelled) = self.cancellations(empty);
        let (edits, provenance) = roots
            .into_iter()
            .map(|mut root| {
                root.members.earlier.retain(|i| !erased.contains(i));
                self.fold(root.file as usize, &root.members).edit(root)
            })
            .unzip();
        self.set_records(next, files, edits, FlatSet { cancelled, provenance })
    }
}
/// A refused range in the previous image names the corresponding original
/// bytes, including the whole pre-image of any replacement it intersects.
/// A point inside new text anchors to that replacement's start. A deletion
/// touching a boundary from outside contributes no bytes to the range.
fn original_range(roots: &[RootPostSpan], lo: u64, hi: u64) -> (u64, u64) {
    let i = roots.partition_point(|s| s.post_hi <= lo);
    let start = match roots.get(i) {
        Some(s) if s.post_lo <= lo => s.pre_lo,
        _ if i == 0 => lo,
        _ => roots[i - 1].pre_hi + (lo - roots[i - 1].post_hi),
    };
    if lo == hi {
        return (start, start);
    }
    let j = roots.partition_point(|s| s.post_lo < hi);
    let end = if j == 0 {
        hi
    } else {
        let s = roots[j - 1];
        s.pre_hi + hi.saturating_sub(s.post_hi)
    };
    (start, end)
}

impl Context<'_> {
    /// R5. Exhaustive table: adding a field to `EditSet` or `SetInsertions`
    /// requires deciding its composition rule here.
    fn set_records(
        &self,
        next: &EditSet,
        files: Vec<FileRef>,
        edits: Vec<Edit>,
        flat: FlatSet,
    ) -> Result<EditSet, ApplyError> {
        let base = self.base;
        if (base.scheme, base.plan, base.transform) != (next.scheme, next.plan, next.transform) {
            return Err(ApplyError::Invalid("inconsistent scheme, plan or transform".into()));
        }
        if !base.rules.is_empty() && !next.rules.is_empty() && base.rules != next.rules {
            return Err(ApplyError::Invalid("inconsistent rule tables".into()));
        }
        let mut subjects = base.subjects.clone();
        subjects.extend(next.subjects.iter().cloned());
        subjects.sort_by_key(|s| s.id);
        subjects.dedup();
        if subjects.windows(2).any(|s| s[0].id == s[1].id) {
            return Err(ApplyError::Invalid("conflicting definitions for one subject".into()));
        }
        let mut out = EditSet {
            scheme: base.scheme,
            plan: base.plan,
            transform: base.transform,
            basis: next.basis,
            round: base.round.max(next.round),
            state: SetState::Accepted,
            files,
            subjects,
            rules: if base.rules.is_empty() { next.rules.clone() } else { base.rules.clone() },
            edits,
            flat: Some(flat),
            groups: vec![],
            changed: vec![],
            reports: vec![],
            instances: vec![],
            kept: vec![],
            unresolved: vec![],
            unresolved_reasons: vec![],
            failures: vec![],
            unparsed: next.unparsed.clone(),
            counters: next.counters.clone(),
            insertions: SetInsertions {
                edits: vec![],
                groups: vec![],
                kept: vec![],
                unresolved: vec![],
                refusals: vec![],
            },
            pins: vec![],
            refusals: vec![],
            residue: vec![],
        };
        append_records(&mut out, base, |p| remap_place(p, self.base_files));
        append_records(&mut out, next, |p| {
            let file = self.pass_files[p.file as usize];
            let (lo, hi) = original_range(&self.spans[file as usize], p.lo, p.hi);
            Place { file, lo, hi }
        });
        union_records(&mut out);
        compact_files(&mut out);
        layout(&out).map_err(map_layout_err)?;
        Ok(out)
    }
}

fn append_records(out: &mut EditSet, input: &EditSet, project: impl Fn(Place) -> Place) {
    for mut c in input.changed.iter().cloned() {
        c.place = project(c.place);
        out.changed.push(c);
    }
    for mut r in input.reports.iter().cloned() {
        r.report.place = r.report.place.map(&project);
        out.reports.push(r);
    }
    for mut s in input.instances.iter().cloned() {
        s.instance.place = project(s.instance.place);
        out.instances.push(s);
    }
    if input.residue.is_empty() {
        return;
    }
    for mut r in input.refusals.iter().cloned() {
        let file = r.file.expect("admitted refusal has a site");
        let p = project(Place { file, lo: r.lo, hi: r.hi });
        (r.file, r.lo, r.hi) = (Some(p.file), p.lo, p.hi);
        r.other = r.other.map(&project);
        out.refusals.push(r);
    }
    // other_insert requires WithGroup, never admitted as residue.
    for mut r in input.insertions.refusals.iter().cloned() {
        let p = project(Place { file: r.file, lo: r.at, hi: r.at });
        (r.file, r.at) = (p.file, p.lo);
        r.other = r.other.map(&project);
        out.insertions.refusals.push(r);
    }
    for mut pin in input.pins.iter().cloned() {
        match &mut pin.site {
            PinSite::Range(p) => *p = project(*p),
            PinSite::Insert(s) => {
                let p = project(Place { file: s.file, lo: s.at, hi: s.at });
                (s.file, s.at) = (p.file, p.lo);
            }
        }
        out.pins.push(pin);
    }
    for mut site in input.residue.iter().cloned() {
        let file = input.file_index(&site.path).expect("validated residue file");
        let p = project(Place { file, lo: site.lo, hi: site.hi });
        (site.lo, site.hi) = (p.lo, p.hi);
        out.residue.push(site);
    }
}

fn union_records(out: &mut EditSet) {
    fn union<T: Ord>(old: &mut Vec<T>, new: &mut Vec<T>) {
        old.append(new);
        old.sort();
        old.dedup();
    }
    out.changed.sort_by(|a, b| (&a.key, a.place, &a.reason).cmp(&(&b.key, b.place, &b.reason)));
    out.changed.dedup_by(|a, b| (a.key, a.place, &a.reason) == (b.key, b.place, &b.reason));
    for c in &mut out.changed {
        let p = c.place;
        let i = out.edits.partition_point(|e| (e.file, e.hi) <= (p.file, p.lo));
        c.in_force = out.edits[i..]
            .iter()
            .take_while(|e| e.file == p.file && e.lo < p.hi)
            .any(|e| e.lo.max(p.lo) < e.hi.min(p.hi));
    }
    out.reports.sort_by(|a, b| a.report.cmp(&b.report));
    out.reports.dedup_by(|a, b| a.report == b.report);
    out.refusals.sort_by(Refusal::cmp_key);
    out.refusals.dedup_by(|a, b| a.cmp_key(b).is_eq());
    out.insertions.refusals.sort_by(InsertRefusal::cmp_key);
    out.insertions.refusals.dedup_by(|a, b| a.cmp_key(b).is_eq());
    out.pins.sort_by_key(|p| p.site);
    out.pins.dedup_by_key(|p| p.site);
    let refused: BTreeSet<_> =
        out.refusals.iter().filter_map(|r| Some((r.file?, r.lo, r.hi))).collect();
    let mut instances = std::mem::take(&mut out.instances);
    instances.retain(|s| {
        let p = s.instance.place;
        out.edited_instance(&p) || refused.contains(&(p.file, p.lo, p.hi))
    });
    instances.sort_by(|a, b| a.instance.cmp(&b.instance));
    instances.dedup_by(|a, b| a.instance == b.instance);
    out.instances = instances;
    out.residue.sort_by(|a, b| (&a.path, a.lo, a.hi).cmp(&(&b.path, b.lo, b.hi)));
    out.residue.dedup_by(|new, old| {
        if (&new.path, new.lo, new.hi) != (&old.path, old.lo, old.hi) {
            return false;
        }
        union(&mut old.expected_entities, &mut new.expected_entities);
        union(&mut old.reasons, &mut new.reasons);
        union(&mut old.observers, &mut new.observers);
        true
    });
}

/// A copy-only source can disappear when its destination is written
/// out. Similarly, outcomes omitted from the image no longer name files.
/// A single visit over the remaining numeric references keeps their
/// relative order while removing those holes.
fn compact_files(set: &mut EditSet) {
    let mut named = vec![false; set.files.len()];
    visit_files(set, |f| named[*f as usize] = true);
    if named.iter().all(|x| *x) {
        return;
    }
    let mut ids = vec![0; named.len()];
    let mut next = 0;
    for (i, &keep) in named.iter().enumerate() {
        if keep {
            ids[i] = next;
            next += 1;
        }
    }
    let mut keep = named.into_iter();
    set.files.retain(|_| keep.next().expect("one slot per file"));
    visit_files(set, |f| *f = ids[*f as usize]);
}

fn visit_files(set: &mut EditSet, mut visit: impl FnMut(&mut u64)) {
    for edit in &mut set.edits {
        visit(&mut edit.file);
        for piece in &mut edit.pieces {
            if let slip_model::edits::Piece::Copy(p) = piece {
                visit(&mut p.file);
            }
        }
    }
    for c in &mut set.changed {
        visit(&mut c.place.file);
    }
    for p in set.reports.iter_mut().filter_map(|r| r.report.place.as_mut()) {
        visit(&mut p.file);
    }
    for s in &mut set.instances {
        visit(&mut s.instance.place.file);
    }
    for r in &mut set.refusals {
        if let Some(f) = &mut r.file {
            visit(f);
        }
        if let Some(p) = &mut r.other {
            visit(&mut p.file);
        }
    }
    for r in &mut set.insertions.refusals {
        visit(&mut r.file);
        if let Some(p) = &mut r.other {
            visit(&mut p.file);
        }
    }
    for p in &mut set.pins {
        match &mut p.site {
            PinSite::Range(p) => visit(&mut p.file),
            PinSite::Insert(s) => visit(&mut s.file),
        }
    }
    let flat = set.flat.as_mut().expect("assembling a flat set");
    for row in flat.provenance.iter_mut().chain(&mut flat.cancelled) {
        for o in &mut row.origins {
            visit(&mut o.file);
        }
    }
}
