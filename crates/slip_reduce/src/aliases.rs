//! Fold rule `U3Aliases`: which side of the split each owned namespace alias of a
//! namespace under `--from` names in the image (design `09` §7 U3,
//! `spec/migrate.md` §2.2).
//!
//! Reads fact kind 24 (`aliases`) from every blob and, once the stay set has
//! converged, writes per-file basis extension 24 ([`AliasMoves`]) with the aliases
//! that name the movers' view. The rows read it: such an alias denotes the movers'
//! view, and its target is respelled. An alias that is not listed is kept, and a use
//! through it whose referent moves is respelled in full (R3).
//!
//! The decision is a union over observers of the alias (its file and offset) and
//! over its re-declarations that one observer sees in the same file:
//!
//! - the stayers' view when a stayer (or an unkeyed declaration) is reached through
//!   it, or when nothing is and a stayer is declared in its target or below;
//! - else the movers' view.
//!
//! No observer's order of declarations is read: where the view the alias names is
//! not declared before it, the image does not parse there, and staying one of the
//! entry's subjects turns the alias back. Two re-declarations in two files are
//! decided apart, for the same reason.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::{
    AliasMove, AliasMoves, AliasesFact, BASIS_EXT_ALIASES, FACT_KIND_ALIASES, FactRow, StayReason,
};

use crate::directives::Sides;
use crate::fold::{FoldContext, FoldRule};

/// What the observers recorded for one alias.
#[derive(Clone, Debug, Default)]
struct Seen {
    targets: BTreeSet<Vec<Vec<u8>>>,
    reached: BTreeSet<Digest>,
    reached_unkeyed: bool,
    /// The offset of an earlier re-declaration in the same file, decided with it.
    joined: Option<u64>,
}

/// Fold rule `u3-aliases`. Adds nothing to the stay set.
#[derive(Clone, Debug, Default)]
pub struct U3Aliases {
    /// By file, then by the alias's byte offset.
    seen: BTreeMap<Vec<u8>, BTreeMap<u64, Seen>>,
    /// Made once per fold at the first `finish_file`.
    sides: Option<Sides>,
}

impl U3Aliases {
    /// Creates an empty rule.
    pub fn new() -> Self {
        Self::default()
    }
}

impl FoldRule for U3Aliases {
    fn name(&self) -> &'static str {
        "u3-aliases"
    }

    fn fact_kinds(&self) -> &[u64] {
        &[FACT_KIND_ALIASES]
    }

    fn reset(&mut self) {
        self.seen.clear();
        self.sides = None;
    }

    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        if kind != FACT_KIND_ALIASES {
            return Ok(());
        }
        let fact = AliasesFact::from_bytes(payload).map_err(|e| e.to_string())?;
        let by_offset = self.seen.entry(file.to_vec()).or_default();
        let mut first: BTreeMap<_, u64> = BTreeMap::new();
        for e in fact.aliases {
            let joined = e.context.and_then(|scope| {
                let lo = *first.entry((scope, e.name)).or_insert(e.lo);
                (lo < e.lo).then_some(lo)
            });
            let seen = by_offset.entry(e.lo).or_default();
            seen.targets.insert(e.target);
            seen.reached.extend(e.reached);
            seen.reached_unkeyed |= e.reached_unkeyed;
            seen.joined = [seen.joined, joined].into_iter().flatten().min();
        }
        Ok(())
    }

    fn step_stay(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        Ok(Vec::new())
    }

    fn finish_file(&mut self, file: &[u8], ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        let Some(by_offset) = self.seen.get(file) else { return Ok(Vec::new()) };
        let sides = self.sides.get_or_insert_with(|| Sides::new(ctx));
        // Each re-declaration joins the first one, which precedes it.
        let mut joined: BTreeMap<u64, Seen> = BTreeMap::new();
        let mut head: BTreeMap<u64, u64> = BTreeMap::new();
        for (&lo, seen) in by_offset {
            let first = seen.joined.and_then(|j| head.get(&j).copied()).unwrap_or(lo);
            head.insert(lo, first);
            let all = joined.entry(first).or_default();
            all.targets.extend(seen.targets.iter().cloned());
            all.reached.extend(&seen.reached);
            all.reached_unkeyed |= seen.reached_unkeyed;
        }
        let holders: BTreeMap<u64, Digest> = joined
            .iter()
            .filter_map(|(&lo, seen)| movers_view(seen, sides, ctx).map(|key| (lo, key)))
            .collect();
        let entries: Vec<AliasMove> = head
            .iter()
            .filter_map(|(&lo, first)| {
                let key = *holders.get(first)?;
                Some(AliasMove { lo, subjects: Sides::named(ctx, [key]) })
            })
            .collect();
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let moves = AliasMoves { entries };
        moves.validate().map_err(str::to_owned)?;
        Ok(vec![FactRow { kind: BASIS_EXT_ALIASES, payload: moves.to_bytes() }])
    }
}

/// The moving unit that holds an alias at the movers' view: the least one reached
/// through it, else the least one its target declares. With it staying, a stayer is
/// reached through the alias, or its target declares one. `None`: the stayers' view.
fn movers_view(seen: &Seen, sides: &Sides, ctx: &FoldContext<'_>) -> Option<Digest> {
    if seen.reached_unkeyed || seen.reached.iter().any(|k| sides.stays(ctx, k)) {
        return None;
    }
    // Observers that disagree on the target read different text.
    let mut targets = seen.targets.iter();
    let (Some(target), None) = (targets.next(), targets.next()) else { return None };
    if let Some(&key) = seen.reached.first() {
        return Some(key);
    }
    if sides.ns_stays(target) != (false, false) {
        return None;
    }
    sides.movers_below(target, 1).first().copied()
}
