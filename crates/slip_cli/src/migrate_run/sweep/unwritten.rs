//! WP-726. A mover stays if the first image writes one of its openings and not
//! another: its class is declared in the new namespace and defined in the old
//! one, say. That image is wrong before it is judged, and no step of the search
//! writes a refused opening. It needs a new plan, as a unit does that stays
//! after a rejection. A mover with no written opening needs none: the map that
//! refused its opening has the old name at each use. The census names it with
//! that refusal.
//!
//! One text, such as a directive, can declare a stayer and movers. The refusal
//! names only those movers then. They stay first, and the rest of the opening
//! only if it is refused again.
use std::collections::btree_map::Entry;

use slip_reduce::fold::DeclarationRoot;

use super::*;
use crate::migrate_run::census::Follows;

/// Every refusal of the planner by file and first byte.
#[derive(Default)]
pub(super) struct Refusals(BTreeMap<Vec<u8>, BTreeMap<u64, Refused>>);

/// The first reason in alphabetical order, with the certificate's word for it
/// if there is one, and the movers that would have to stay for the opening to
/// be written. A refusal of the planner names one at least.
struct Refused {
    why: String,
    named: BTreeSet<Digest>,
}

/// The units of the refused openings, each with the planner's word for the first
/// refusal and that opening. The census asks for one only where it would say
/// `base`, which gives no reason.
pub(super) type Movers = BTreeMap<Digest, (String, Site)>;

/// An opening that the edits leave as it is, and the units that it leaves.
pub(super) struct Unwritten<'t> {
    pub file: &'t [u8],
    pub root: &'t DeclarationRoot,
    pub units: BTreeSet<Digest>,
}

impl Unwritten<'_> {
    pub(super) fn at(&self) -> Site {
        let root = self.root;
        let (lo, hi) = root.sites.first().copied().unwrap_or((root.open, root.open));
        site(self.file, lo, hi)
    }
}

/// Why a mover stays: the opening, the planner's word for its refusal, and
/// if that names the mover (`named`) or the whole opening stays.
struct Held {
    at: Site,
    reason: String,
    named: bool,
}

impl Refusals {
    pub(super) fn observe(&mut self, shard: &Shard) {
        let Some(edits) = &shard.edits else { return };
        for c in edits.claims.iter().filter(|c| c.stance == Stance::Refuse) {
            // What follows the first word of a note names a place.
            let note = c.notes.iter().map(|n| String::from_utf8_lossy(n)).find_map(|n| {
                n.split([' ', '(']).next().filter(|w| !w.is_empty()).map(ToOwned::to_owned)
            });
            let mut why = c.reason.name().to_owned();
            why.extend(note.into_iter().flat_map(|word| [":".to_owned(), word]));
            let path = &edits.files[c.file as usize].path;
            if !self.0.contains_key(path) {
                self.0.insert(path.clone(), BTreeMap::new());
            }
            let named = c.subjects.iter().copied();
            match self.0.get_mut(path).unwrap().entry(c.lo) {
                Entry::Vacant(new) => {
                    new.insert(Refused { why, named: named.collect() });
                }
                Entry::Occupied(mut old) => {
                    let old = old.get_mut();
                    old.named.extend(named);
                    if why < old.why {
                        old.why = why;
                    }
                }
            }
        }
    }

    /// The refusals of an opening. They are at its first token. The fold keeps
    /// the units of an opening whose name cannot be written, so none is at the
    /// name.
    fn of(&self, opening: &Unwritten) -> Option<&Refused> {
        self.0.get(opening.file)?.get(&opening.root.open)
    }
}

impl Trace {
    /// The plans in which movers stay for an opening that is not written. Null
    /// if the rule is off.
    pub(super) fn unwritten(&self) -> Value {
        if self.unwritten_off { Value::Null } else { Value::Array(self.unwritten.clone()) }
    }
}

impl Projection {
    /// Pin each mover that the first image moves in one opening and leaves in
    /// another. False if there is none, or if the fold refuses the plan in
    /// which they stay.
    pub(super) fn keep_unwritten(
        &mut self,
        basis: &Basis<'_>,
        first_id: Digest,
        plan: &FoldOutput,
        table: &Physical,
        driver: &Driver,
    ) -> Result<bool> {
        self.trace.unwritten_off = basis.args.passes > 1;
        let Ok((_, set, _)) = self.edits(basis, Some(first_id))? else { return Ok(false) };
        let (openings, moved) = Self::openings(table, &set);
        for opening in &openings {
            let Some(refused) = self.refusals.of(opening) else { continue };
            // The census has only the planner's word, as for a refused name.
            let word = refused.why.split(':').next().unwrap_or_default();
            for &key in &opening.units {
                self.refused.entry(key).or_insert_with(|| (word.to_owned(), opening.at()));
            }
        }
        // A later pass starts from this one's image and may write the opening.
        // The report and the text say that the rule is off.
        if self.trace.unwritten_off {
            return Ok(false);
        }
        let mut unwritten = BTreeMap::new();
        for opening in openings {
            for (key, held) in self.held(&opening, &moved, plan) {
                unwritten.entry(key).or_insert(held);
            }
        }
        if unwritten.is_empty() {
            return Ok(false);
        }
        let name = |key: &Digest| table.label(key).unwrap_or_default().to_owned();
        let pins = self.pins.iter().chain(unwritten.keys()).copied().collect();
        let Some(refold) = basis.refold else { return Ok(false) };
        let (follows, refused) = match refold(&pins, driver) {
            Ok(follows) => (follows, None),
            Err(why) => (Follows::new(), Some(why)),
        };
        let units = unwritten.iter().map(|(key, held)| {
            let step = if held.named { NAMED } else { "whole_opening" };
            json_obj(vec![
                ("key", Value::Str(key.to_string())),
                ("name", Value::Str(name(key))),
                ("reason", Value::Str(held.reason.clone())),
                ("step", Value::Str(step.into())),
                ("opening", blame::location(&held.at)),
            ])
        });
        let followers = follows.iter().map(|(key, (name, of))| {
            json_obj(vec![
                ("key", Value::Str(key.to_string())),
                ("name", Value::Str(name.clone())),
                ("follows", of.map_or(Value::Null, |of| Value::Str(of.to_string()))),
            ])
        });
        let mut row = vec![
            ("map_round", json_u64(basis.round)),
            ("units", Value::Array(units.collect())),
            ("followers", Value::Array(followers.collect())),
        ];
        let kept = refused.is_none();
        row.extend(refused.map(|why| ("refused", Value::Str(why))));
        self.trace.unwritten.push(json_obj(row));
        if kept {
            for (key, held) in unwritten {
                let reason = format!("unwritten_opening:{}", held.reason);
                let _ = writeln!(self.explain, "adopted\t{key}\topening\t0\t{reason}\tunit");
                self.pins.insert(key);
                self.trace.causes.insert(key, reason);
            }
            self.trace.follows.extend(follows.into_iter().map(|(key, (_, of))| (key, of)));
        }
        Ok(kept)
    }

    /// The movers of this opening that have to stay, as another opening of each
    /// is written. The first time that is only those that the refusal names, if
    /// it does not name every mover and each of them has such an opening. One
    /// that has none would keep back what is tied to it, which moves as it is.
    fn held(
        &mut self,
        opening: &Unwritten,
        moved: &BTreeSet<Digest>,
        plan: &FoldOutput,
    ) -> Vec<(Digest, Held)> {
        // The planner writes or refuses each opening that holds a mover. The
        // exception is an opening that a macro's body writes: if the body
        // cannot be edited, the fold keeps its units (`unwritable_opening`). An
        // opening without a refusal would be left to the judgment.
        let Some(refused) = self.refusals.of(opening) else { return Vec::new() };
        let mut movers = opening.units.clone();
        movers.retain(|key| plan.mover_units.binary_search(key).is_ok());
        let split: BTreeSet<_> = movers.intersection(moved).copied().collect();
        // None can stay for this opening now, so its first step is still to
        // come. A mover can have a written opening in a later plan.
        if split.is_empty() {
            return Vec::new();
        }
        let named = &refused.named;
        let place = (opening.file.to_vec(), opening.root.open);
        let first = self.trace.refused_before.insert(place);
        let named_only = first && named.len() < movers.len() && named.is_subset(&split);
        let stay = if named_only { named } else { &split };
        let held = || Held { at: opening.at(), reason: refused.why.clone(), named: named_only };
        stay.iter().map(|&key| (key, held())).collect()
    }
}

/// The step of a mover that stays since the refusal names it.
const NAMED: &str = "named_in_the_refusal";

/// What a run with more than one pass prints, since the rule is off in it.
pub(in super::super) const OFF: &str =
    "openings that are not written keep no mover back: --passes is above 1";

/// One line for each opening that was not written, with what stays for it.
pub(in super::super) fn text(out: &mut dyn Write, ladders: &Value) {
    let rows = |v: &Value, key| {
        v.get(key).and_then(Value::as_array).map(<[Value]>::to_vec).unwrap_or_default()
    };
    let field = |v: &Value, key| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    for step in rows(ladders, "unwritten_openings") {
        let mut openings = BTreeMap::<_, u64>::new();
        for unit in rows(&step, "units") {
            let at = unit.get("opening");
            let lo = at.and_then(|at| at.get("lo")).and_then(Value::as_u64).unwrap_or_default();
            let path = at.map(|at| field(at, "path")).unwrap_or_default();
            let named = field(&unit, "step") == NAMED;
            *openings.entry((path, lo, field(&unit, "reason"), named)).or_default() += 1;
        }
        for ((path, lo, reason, named), units) in openings {
            let step = if named { "named in the refusal" } else { "the whole opening" };
            let _ =
                writeln!(out, "not written {path}:{lo}: {units} mover(s) stay, {reason} ({step})");
        }
        let followers = rows(&step, "followers").len();
        if followers != 0 {
            let _ = writeln!(out, "with them {followers} unit(s) stay that are tied to one");
        }
        if step.get("refused").is_some() {
            let _ = writeln!(out, "they move all the same: {}", field(&step, "refused"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec §2.2, WP-726. What another claim says at an opening is no refusal,
    /// and the reasons of two readers do not depend on their order.
    #[test]
    fn only_a_refusal_says_why_an_opening_is_not_written() {
        let raw = include_bytes!("../../../../slip_model/tests/golden/shard-edits.json");
        let shard = Shard::from_json(&slip_model::json::parse(raw).unwrap()).unwrap();
        let claim = |stance, reason, subject| {
            let mut shard = shard.clone();
            let claims = &mut shard.edits.as_mut().unwrap().claims;
            claims.truncate(1);
            let claim = &mut claims[0];
            (claim.stance, claim.reason) = (stance, reason);
            (claim.notes, claim.subjects) = (vec![], vec![Digest([subject; 32])]);
            shard
        };
        let kept = claim(Stance::Keep, Reason::Crossing, 1);
        let split = claim(Stance::Refuse, Reason::StayNotHonoured, 2);
        let body = claim(Stance::Refuse, Reason::MacroBody, 3);
        let edits = shard.edits.as_ref().unwrap();
        let first = &edits.claims[0];
        let path = &edits.files[first.file as usize].path;
        for order in [[&kept, &split, &body], [&body, &split, &kept]] {
            let mut refusals = Refusals::default();
            for shard in order {
                refusals.observe(shard);
            }
            let refused = &refusals.0[path][&first.lo];
            assert_eq!(refused.why, "macro_body");
            assert_eq!(refused.named, BTreeSet::from([Digest([2; 32]), Digest([3; 32])]));
        }
    }
}
