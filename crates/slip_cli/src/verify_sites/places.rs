//! Judge each declared place on its own write (verify §4.5).
//! The sweep reads replacements once. On the return from a child, its
//! parent gets the summary of *all* the child's edits, but only those
//! the child cannot account for enter the parent's remaining write.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use slip_digest::tree::DeclaredSite;
use slip_model::Digest;
use slip_model::edits::{GroupMember, Place};
use slip_model::editset::EditSet;
use slip_model::overlay::Overlay;

use super::{Sites, map_place, overlay_file};

/// One group is named by its first replacement. An ungrouped edit names
/// itself. An indivisible request lists no groups, even for many writes.
fn groups(set: &EditSet, indivisible: bool) -> Vec<usize> {
    let mut ids: Vec<_> = (0..set.edits.len()).collect();
    if indivisible {
        ids.fill(0);
        return ids;
    }
    for g in &set.groups {
        for &i in g {
            ids[i as usize] = g[0] as usize;
        }
    }
    for g in &set.insertions.groups {
        let mut replacements = g.iter().filter_map(|m| match *m {
            GroupMember::Replace(i) => Some(i as usize),
            GroupMember::Insert(_) => None,
        });
        if let Some(first) = replacements.next() {
            for i in replacements {
                ids[i] = first;
            }
        }
    }
    ids
}

#[derive(Clone, Copy, Default)]
enum Writes {
    #[default]
    Empty,
    One {
        group: usize,
        lo: u64,
        hi: u64,
    },
    Mixed,
}

impl Writes {
    fn plus(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, w) | (w, Self::Empty) => w,
            (Self::One { group, lo, hi }, Self::One { group: g, lo: a, hi: b }) if group == g => {
                Self::One { group, lo: lo.min(a), hi: hi.max(b) }
            }
            _ => Self::Mixed,
        }
    }
}

struct Candidate {
    place: Place,
    owners: BTreeSet<Digest>,
    parent: Option<usize>,
    crossed: bool,
    contained: bool,
    all: Writes,
    rest: Writes,
    exact: Writes,
}

impl Candidate {
    /// The span of the own write, and what to leave for the parent.
    /// A replacement of the entire place in a different group carries
    /// this place. It stays in the parent's remaining write.
    fn own(&self) -> Option<((u32, u32), Writes)> {
        if self.crossed {
            return None;
        }
        let (write, left) = match self.all {
            Writes::Empty => return None,
            Writes::One { .. } => (self.all, Writes::Empty),
            Writes::Mixed => match self.rest.plus(self.exact) {
                Writes::Mixed => (self.rest, self.exact),
                w => (w, Writes::Empty),
            },
        };
        let Writes::One { lo, hi, .. } = write else { return None };
        Some(((lo.try_into().ok()?, hi.try_into().ok()?), left))
    }

    fn judge(&self, set: &EditSet, overlay: &Overlay) -> Option<Valid> {
        let (write, left) = self.own()?;
        let Place { file, lo, hi } = self.place;
        let idx = set.insertions.edits.partition_point(|i| (i.file, i.at) <= (file, lo));
        if set.insertions.edits.get(idx).is_some_and(|i| i.file == file && i.at < hi) {
            return None;
        }
        let f = &set.files[file as usize];
        let of = overlay_file(overlay, &f.path)?;
        if of.pre.content != f.content || of.pre.size != f.size {
            return None;
        }
        let carried = self.contained || !matches!(left, Writes::Empty);
        let site = |lo: u64, hi: u64, write| {
            Some(DeclaredSite {
                file: f.path.clone(),
                lo: u32::try_from(lo).ok()?,
                hi: u32::try_from(hi).ok()?,
                write,
                carried,
            })
        };
        let pre = site(lo, hi, write)?;
        let post = if carried {
            None
        } else {
            let (a, b) = map_place(of, lo, hi)?;
            Some(site(a, b, (a.try_into().ok()?, b.try_into().ok()?))?)
        };
        Some(Valid { pre, post, left })
    }
}

struct Valid {
    pre: DeclaredSite,
    post: Option<DeclaredSite>,
    left: Writes,
}

/// Equal starts open outside first. A place opens before the replacement
/// of its exact range, so the replacement is still available to `own`.
enum Event {
    Place(usize),
    Edit(usize),
}

fn sweep(set: &EditSet, groups: &[usize], nodes: &mut [Candidate]) -> Vec<usize> {
    let places = nodes.iter().enumerate().map(|(i, c)| (c.place, Event::Place(i)));
    let edits = set
        .edits
        .iter()
        .enumerate()
        .map(|(i, e)| (Place { file: e.file, lo: e.lo, hi: e.hi }, Event::Edit(i)));
    let mut events: Vec<_> = places.chain(edits).collect();
    events.sort_unstable_by_key(|(p, event)| {
        (p.file, p.lo, Reverse(p.hi), matches!(event, Event::Edit(_)))
    });
    let mut order = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut ends = Vec::new();
    for (p, event) in events {
        let mut parent = None;
        let mut crossed = false;
        open.retain(|&i| {
            let node = &mut nodes[i];
            if node.place.file != p.file || node.place.hi <= p.lo {
                return false;
            }
            if node.place.hi < p.hi {
                node.crossed = true;
                crossed = true;
            } else {
                parent = Some(i);
            }
            true
        });
        // The edit-set reader guarantees replacements are disjoint or nested.
        while ends.last().is_some_and(|&end| end <= (p.file, p.lo)) {
            ends.pop();
        }
        match event {
            Event::Place(i) => {
                let c = &mut nodes[i];
                c.parent = parent;
                c.crossed = crossed || ends.last().is_some_and(|&end| end < (p.file, p.hi));
                c.contained = !ends.is_empty();
                open.push(i);
                order.push(i);
            }
            Event::Edit(i) => {
                ends.push((p.file, p.hi));
                if let Some(n) = parent {
                    let c = &mut nodes[n];
                    let w = Writes::One { group: groups[i], lo: p.lo, hi: p.hi };
                    c.all = c.all.plus(w);
                    if p == c.place {
                        c.exact = w;
                    } else {
                        c.rest = c.rest.plus(w);
                    }
                }
            }
        }
    }
    order
}

pub(super) fn collect(
    set: &EditSet,
    overlay: &Overlay,
    keys: &[Digest],
    indivisible: bool,
) -> Sites {
    let mut candidates = BTreeMap::<Place, BTreeSet<Digest>>::new();
    let mut seen = BTreeSet::new();
    for c in &set.changed {
        if c.in_force && keys.binary_search(&c.key).is_ok() {
            seen.insert(c.key);
            candidates.entry(c.place).or_default().insert(c.key);
        }
    }
    if seen.len() != keys.len() {
        return Sites::default();
    }
    let mut nodes: Vec<_> = candidates
        .into_iter()
        .map(|(place, owners)| Candidate {
            place,
            owners,
            parent: None,
            crossed: false,
            contained: false,
            all: Writes::Empty,
            rest: Writes::Empty,
            exact: Writes::Empty,
        })
        .collect();
    let order = sweep(set, &groups(set, indivisible), &mut nodes);
    let mut out = Sites::default();
    let mut valid = Vec::new();
    for i in order.into_iter().rev() {
        let c = &nodes[i];
        let all = c.all;
        let left = if let Some(v) = c.judge(set, overlay) {
            let left = v.left;
            valid.push((i, v));
            left
        } else {
            out.invalid_files.insert(set.files[c.place.file as usize].path.clone());
            all
        };
        if let Some(parent) = c.parent {
            // Every holder that could use the outer hole must also
            // declare this child. A single common key cannot answer
            // for another observer of the same source text.
            let incoming = if nodes[parent].owners.is_subset(&c.owners) { left } else { all };
            let p = &mut nodes[parent];
            p.all = p.all.plus(all);
            p.rest = p.rest.plus(incoming);
        }
    }
    // Keep the same indices on both images. Carried sites are a suffix
    // of the pre-image and have no post-image entry at all.
    valid.sort_unstable_by_key(|(i, v)| (v.pre.carried, *i));
    for (i, v) in valid {
        for &key in &nodes[i].owners {
            out.owners.entry(key).or_default().push(out.pre.len());
        }
        out.pre.push(v.pre);
        out.post.extend(v.post);
    }
    out
}
