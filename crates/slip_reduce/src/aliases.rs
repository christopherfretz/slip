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
//! Extension 43 ([`SplitAliases`]) has the aliases for which two observers recorded
//! two targets, with their re-declarations: the rows never write the target of such
//! an alias (WP-1036).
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
    AliasMove, AliasMoves, AliasesFact, BASIS_EXT_ALIASES, FACT_KIND_ALIASES, FactRow,
    SplitAliases, StayReason,
};

use crate::directives::Sides;
use crate::fold::{FoldContext, FoldRule};

/// What the observers recorded for one alias.
#[derive(Clone, Debug, Default)]
struct Seen {
    targets: BTreeSet<Vec<Vec<u8>>>,
    reached: BTreeSet<Digest>,
    reached_unkeyed: bool,
    /// Declared in a block.
    local: bool,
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

    // For a second fold with the same options.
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
            let local = e.context.is_none();
            let joined = e.context.and_then(|scope| {
                let lo = *first.entry((scope, e.name)).or_insert(e.lo);
                (lo < e.lo).then_some(lo)
            });
            let seen = by_offset.entry(e.lo).or_default();
            seen.targets.insert(e.target);
            seen.reached.extend(e.reached);
            seen.reached_unkeyed |= e.reached_unkeyed;
            seen.local |= local;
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
            all.local |= seen.local;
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
        let split = head.iter().filter(|(_, first)| joined[first].targets.len() > 1);
        let split = SplitAliases(split.map(|(&lo, _)| lo).collect());
        let mut rows = Vec::new();
        if !entries.is_empty() {
            let moves = AliasMoves { entries };
            moves.validate().map_err(str::to_owned)?;
            rows.push(FactRow { kind: BASIS_EXT_ALIASES, payload: moves.to_bytes() });
        }
        if !split.0.is_empty() {
            rows.push(split.into_row());
        }
        Ok(rows)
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
    let splits = sides.ns_stays(target) != (false, false);
    match seen.reached.first() {
        // The digest of a function holds the target of an alias in it, which is
        // another one where a dependency opens `--to` too. Kept, it is the same.
        Some(&key) if !(seen.local && splits) => return Some(key),
        None if !splits => {}
        _ => return None,
    }
    sides.movers_below(target, 1).first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fold::EntityInfo;
    use slip_model::keys::KeyKind;
    use slip_model::migrate::{AliasEntry, BASIS_FILE_EXT_SPLIT_ALIASES, MigrateRule, Policy};

    fn k(n: u8) -> Digest {
        Digest([n; 32])
    }

    fn path(names: &str) -> Vec<Vec<u8>> {
        names.split("::").map(|n| n.as_bytes().to_vec()).collect()
    }

    /// A namespace-scope alias `name` of `legacy::in` at `lo`.
    fn alias(name: &str, lo: u64, reached: &[u8]) -> AliasEntry {
        AliasEntry {
            name: name.into(),
            lo,
            hi: lo + 9,
            target: path("legacy::in"),
            reached: reached.iter().map(|&n| k(n)).collect(),
            reached_unkeyed: false,
            context: Some(Vec::new()),
        }
    }

    /// The offsets of the aliases at the movers' view, with the unit that holds each. An
    /// observer is one row of `facts`. The movers are 1 (`legacy::in::a`), 2
    /// (`legacy::in::b`) and, with `below`, 3 (`legacy::in::sub::c`). 9 is declared by a
    /// dependency in `dep`.
    fn decide(facts: &[Vec<AliasEntry>], dep: &str, stay: &[u8]) -> Vec<(u64, u8)> {
        let (moved, split) = decide_split(facts, dep, stay);
        assert_eq!(split, [], "one target in each observer");
        moved
    }

    /// [`decide`], and the offsets of the aliases with two targets.
    fn decide_split(
        facts: &[Vec<AliasEntry>],
        dep: &str,
        stay: &[u8],
    ) -> (Vec<(u64, u8)>, Vec<u64>) {
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let entity = |n: u8, namespace: &str, ever_dependency| EntityInfo {
            key: k(n),
            kind: KeyKind::Function,
            name: format!("{namespace}::f{n}"),
            namespace_path: path(namespace),
            designator: None,
            ever_dependency,
            ever_owned: !ever_dependency,
            ever_unit: true,
            units: BTreeSet::new(),
        };
        let entities = [
            entity(1, "legacy::in", false),
            entity(2, "legacy::in", false),
            entity(3, "legacy::in::sub", false),
            entity(9, dep, true),
        ];
        // The fold holds a dependency's unit before any rule asks.
        let held = stay.iter().map(|&n| (n, StayReason::S3Policy));
        let held = held.chain([(9, StayReason::S1Dependency)]);
        let stay_set = held.map(|(n, why)| (k(n), BTreeSet::from([why]))).collect();
        let ctx = FoldContext {
            rule: &rule,
            policy: &Policy::default(),
            stay_set: &stay_set,
            entities: &entities.into_iter().map(|e| (e.key, e)).collect(),
            local_entities: &BTreeMap::new(),
            residents: &BTreeMap::new(),
            local_residents: &BTreeMap::new(),
            readers: &crate::fold::Readers::default(),
            proposes: false,
        };
        let mut fold = U3Aliases::new();
        for aliases in facts {
            let row = AliasesFact { aliases: aliases.clone() }.into_row();
            fold.ingest(b"/a.h", row.kind, &row.payload, 1).unwrap();
        }
        assert!(fold.finish_file(b"/other.h", &ctx).unwrap().is_empty());
        let (mut entries, mut split) = (Vec::new(), Vec::new());
        for row in fold.finish_file(b"/a.h", &ctx).unwrap() {
            if row.kind == BASIS_FILE_EXT_SPLIT_ALIASES {
                split.extend(SplitAliases::from_bytes(&row.payload).unwrap().0);
            } else {
                assert_eq!(row.kind, BASIS_EXT_ALIASES);
                entries.extend(AliasMoves::from_bytes(&row.payload).unwrap().entries);
            }
        }
        let subject = |e: AliasMove| {
            let [(key, _)] = &e.subjects[..] else { panic!("{e:?}") };
            (e.lo, key.0[0])
        };
        (entries.into_iter().map(subject).collect(), split)
    }

    #[test]
    fn an_alias_names_the_side_of_what_is_reached_through_it() {
        let one = |reached: &[u8], stay: &[u8]| {
            decide(&[vec![alias("L", 10, reached)]], "legacy::in", stay)
        };
        // All move, all stay, both. The least mover holds the decision.
        assert_eq!(one(&[1, 2], &[]), [(10, 1)]);
        assert_eq!(one(&[9], &[]), []);
        assert_eq!(one(&[1, 9], &[]), []);
        assert_eq!(one(&[1, 2], &[2]), []);
        assert_eq!(one(&[1], &[2]), [(10, 1)]);
        // A key that no fact declares does not move.
        assert_eq!(one(&[1, 7], &[]), []);
        let mut keyless = alias("L", 10, &[1]);
        keyless.reached_unkeyed = true;
        assert_eq!(decide(&[vec![keyless]], "other", &[]), []);
    }

    #[test]
    fn an_unused_alias_names_the_side_of_what_its_target_declares() {
        let one = |dep, stay: &[u8]| decide(&[vec![alias("L", 10, &[])]], dep, stay);
        assert_eq!(one("other", &[]), [(10, 1)]);
        assert_eq!(one("legacy::in", &[]), []);
        assert_eq!(one("legacy::in::sub", &[]), []);
        assert_eq!(one("other", &[1]), []);
        // Nothing of the enclosing namespace is in it.
        assert_eq!(one("legacy", &[]), [(10, 1)]);
    }

    #[test]
    fn one_alias_is_decided_by_all_that_see_it() {
        // Two observers of one declaration.
        let of = |x: &[u8], y: &[u8]| {
            decide(&[vec![alias("L", 10, x)], vec![alias("L", 10, y)]], "legacy::in", &[])
        };
        assert_eq!(of(&[2], &[1]), [(10, 1)]);
        assert_eq!(of(&[1], &[9]), []);
        // Declared again: one observer sees both, or two observers one each.
        let twice = |y: &[u8]| vec![alias("L", 10, &[1]), alias("L", 30, y)];
        assert_eq!(decide(&[twice(&[2])], "legacy::in", &[]), [(10, 1), (30, 1)]);
        assert_eq!(decide(&[twice(&[9])], "legacy::in", &[]), []);
        let [first, second] = <[AliasEntry; 2]>::try_from(twice(&[9])).unwrap();
        assert_eq!(decide(&[vec![first], vec![second]], "legacy::in", &[]), [(10, 1)]);
        // Another name, and two blocks.
        let other = vec![alias("L", 10, &[1]), alias("M", 30, &[9])];
        assert_eq!(decide(&[other], "legacy::in", &[]), [(10, 1)]);
        let blocks: Vec<_> =
            twice(&[9]).into_iter().map(|a| AliasEntry { context: None, ..a }).collect();
        assert_eq!(decide(std::slice::from_ref(&blocks), "other", &[]), [(10, 1)]);
        // In a block an alias of a namespace that has a part that stays is kept.
        assert_eq!(decide(&[blocks], "legacy::in", &[]), []);
    }

    #[test]
    fn observers_that_read_another_target_keep_the_alias() {
        let mut other = alias("L", 10, &[]);
        other.target = path("legacy");
        let facts = [vec![alias("L", 10, &[1]), alias("K", 50, &[1])], vec![other]];
        assert_eq!(decide_split(&facts, "other", &[]), (vec![(50, 1)], vec![10]));
    }

    /// A use without a key that only a re-declaration reaches keeps the alias.
    #[test]
    fn a_keyless_use_behind_a_redeclaration_keeps_the_alias() {
        let mut second = alias("L", 30, &[]);
        second.reached_unkeyed = true;
        assert_eq!(decide(&[vec![alias("L", 10, &[1]), second]], "other", &[]), []);
    }

    /// Two aliases with one name in two namespaces of one file are decided apart.
    #[test]
    fn one_name_in_two_namespaces_is_two_aliases() {
        let mut second = alias("L", 30, &[9]);
        second.context = Some(path("y"));
        assert_eq!(decide(&[vec![alias("L", 10, &[1]), second]], "other", &[]), [(10, 1)]);
    }

    /// Two observers that join a line to two first lines: the earlier one counts.
    #[test]
    fn a_line_joins_the_least_first_line() {
        let x = vec![alias("L", 10, &[9]), alias("L", 30, &[])];
        let y = vec![alias("L", 20, &[1]), alias("L", 30, &[2])];
        assert_eq!(decide(&[x, y], "other", &[]), [(20, 1)]);
    }

    /// A re-declaration that another observer reads with another target keeps the alias.
    #[test]
    fn a_redeclaration_with_another_target_keeps_the_alias() {
        let mut other = alias("L", 30, &[]);
        other.target = path("legacy::in::sub");
        let both = vec![alias("L", 10, &[1]), alias("L", 30, &[])];
        assert_eq!(decide_split(&[both, vec![other]], "other", &[]), (vec![], vec![10, 30]));
    }
}
