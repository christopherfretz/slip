//! WP-1068 (`spec/landed/migrate/WP-1068.md`): the entities that stay by a rule of their
//! own, and what stays only because it is tied to one of them.

use super::Physical;
use crate::fold::{FoldOutput, StayWhy, macro_locals, unordered_link};
use slip_model::Digest;
use slip_model::migrate::StayReason;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The arms of the ties along which the fixed point goes from one stay to the next.
const TIES: [&str; 6] = [
    "primary_to_dependent",
    "dependent_to_primary",
    "physical_friend",
    "ordinary_lookup",
    macro_locals::LOCAL,
    macro_locals::USER,
];
/// An entity that its unit's text writes. It is no unit, and nothing is tied to it.
const UNIT_TEXT: &str = "unit_text";

/// An entity that stays by a rule of its own.
#[derive(Clone, Debug)]
pub struct StayRoot<'a> {
    pub why: &'a StayWhy,
    /// How many entities without a rule of their own the ties reach from it.
    pub followers: u64,
}

/// The roots of a stay set.
#[derive(Clone, Debug)]
pub struct StayRoots<'a> {
    /// The one with the most followers first, then by name.
    pub roots: Vec<StayRoot<'a>>,
    /// The followers of all roots, each counted once.
    pub followers: BTreeSet<Digest>,
}

impl FoldOutput {
    /// The roots among the owned units that stay, and any dependency that has followers.
    /// The followers are counted over all ties of the fold: `stay_why` has only the first
    /// path to each. None if the fold kept no table of its ties.
    #[must_use]
    pub fn stay_roots(&self) -> Option<StayRoots<'_>> {
        let table = self.physical.as_ref()?;
        // A report can have rows for what the judge kept back. The fold did not.
        let rows = self.stay_why.iter().filter(|why| self.stay_set.contains(&why.key));
        let (tied, own): (Vec<_>, Vec<_>) = rows
            .filter(|why| why.rule.is_some() && why.arm != UNIT_TEXT)
            .partition(|why| TIES.contains(&&*why.arm));
        let tied: BTreeSet<_> = tied.iter().map(|why| why.key).collect();
        let own: BTreeMap<_, _> = own.into_iter().map(|why| (why.key, why)).collect();
        let mut out = StayRoots { roots: Vec::new(), followers: BTreeSet::new() };
        let mut seen = BTreeSet::new();
        for key in own.keys() {
            if seen.contains(key) {
                continue;
            }
            // These ties have no direction, so the roots that they join have the same
            // followers.
            let all = table.close([*key]);
            let followers: BTreeSet<_> =
                table.close_forward(&all).intersection(&tied).copied().collect();
            for why in all.iter().filter_map(|key| own.get(key)) {
                let owned = || {
                    let dependency = why.rule == Some(StayReason::S1Dependency);
                    !dependency || self.stayer_units.binary_search(&why.key).is_ok()
                };
                if !followers.is_empty() || owned() {
                    out.roots.push(StayRoot { why, followers: followers.len() as u64 });
                }
            }
            out.followers.extend(followers);
            seen.extend(all);
        }
        out.roots.sort_by_key(|root| {
            let why = root.why;
            (Reverse(root.followers), &why.name, &why.at, why.key)
        });
        Some(out)
    }
}

impl Physical {
    /// Those of `among` that stay with `key`, as [`FoldOutput::stay_roots`] counts them.
    #[must_use]
    pub fn followers_of(&self, key: &Digest, among: &BTreeSet<Digest>) -> BTreeSet<Digest> {
        self.close_forward(&self.close([*key])).intersection(among).copied().collect()
    }

    /// All that stays with `keys`, which the ties without a direction have closed: along
    /// those with one too.
    fn close_forward(&self, keys: &BTreeSet<Digest>) -> BTreeSet<Digest> {
        let mut all = keys.clone();
        let mut todo: Vec<_> = keys.iter().copied().collect();
        while let Some(key) = todo.pop() {
            for &to in self.follows.get(&key).into_iter().flat_map(BTreeMap::keys) {
                let more = self.close([to]);
                todo.extend(more.difference(&all));
                all.extend(more);
            }
        }
        all
    }

    /// Those of `among` that are tied to `key` without another between them, with the
    /// kind of the tie, by name and then by place. The facts mark the tie of a friend line
    /// that defines the friend, or of a friend whose every declaration is a friend line. The
    /// tie of a friend line that does not define a friend which is also declared outside a
    /// friend line is `other`. As in [`Self::nearest_ties`], the entities of a shared text are all tied to
    /// each other.
    #[must_use]
    pub fn directly_tied(
        &self,
        key: &Digest,
        among: &BTreeSet<Digest>,
    ) -> Vec<(Digest, &'static str)> {
        let mut ties = BTreeMap::new();
        for &to in self.links.get(key).into_iter().flatten() {
            let kind = self.edge_kinds.get(&unordered_link(*key, to)).copied();
            ties.insert(to, kind.unwrap_or("other"));
        }
        for (&to, &tie) in self.follows.get(key).into_iter().flatten() {
            ties.entry(to).or_insert(tie);
        }
        let bodies = self.bodies.sites.values();
        for body in bodies.filter(|body| body.reason.is_none() && body.subjects.contains(key)) {
            for &to in &body.subjects {
                ties.entry(to).or_insert("shared_text");
            }
        }
        ties.retain(|to, _| to != key && among.contains(to));
        let places = self.places(&ties.keys().copied().collect());
        let mut ties: Vec<_> = ties.into_iter().collect();
        ties.sort_by_key(|(to, _)| (self.label(to), places.get(to), *to));
        ties
    }

    /// Where the longest written declaration of each of `keys` is: its file and its first
    /// byte. A class has its body there, and not a declaration ahead of it.
    #[must_use]
    pub fn places(&self, keys: &BTreeSet<Digest>) -> BTreeMap<Digest, (&[u8], u64)> {
        let mut longest = BTreeMap::<Digest, (Reverse<u64>, &[u8], u64)>::new();
        for (path, rows) in &self.declarations {
            for row in rows {
                let place = (Reverse(row.hi.saturating_sub(row.lo)), path.as_slice(), row.lo);
                for key in row.keys.intersection(keys) {
                    let first = longest.entry(*key).or_insert(place);
                    *first = place.min(*first);
                }
            }
        }
        longest.into_iter().map(|(key, (_, path, lo))| (key, (path, lo))).collect()
    }
}

#[cfg(test)]
mod tests;
