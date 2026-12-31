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
//!
//! WP-980. In a judged run a stay is a line of the steps file. What the rule keeps
//! back there is for the list of causes, and the image is not published.
use std::collections::btree_map::Entry;

use slip_reduce::fold::{DeclarationRoot, StayWhy};

use super::*;
use crate::migrate_run::census::Follows;

/// Every refusal of the planner by file and first byte.
#[derive(Default)]
pub(super) struct Refusals(BTreeMap<Vec<u8>, BTreeMap<u64, Refused>>);

/// The first reason in alphabetical order, with the certificate's word for it
/// if there is one, the whole of what that refusal says, and the movers that would
/// have to stay for the opening to be written. A refusal of the planner names one at
/// least.
struct Refused {
    why: String,
    said: String,
    named: BTreeSet<Digest>,
}

/// The units of the refused openings, each with the planner's word for the first
/// refusal and that opening. The census asks for one only where it would say
/// `base`, which gives no reason.
pub(super) type Movers = BTreeMap<Digest, (String, Site)>;

/// An opening that the edits leave as it is, and the movers that it leaves.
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
    said: String,
    named: bool,
}

/// An opening that is not written and for which movers stay that no line of the
/// steps file names.
#[derive(Clone, Default)]
pub(super) struct Gap {
    /// The planner's word for the refusal, and the whole of what it says. A later
    /// plan of the run can say another.
    said: BTreeSet<(String, String)>,
    pub movers: BTreeSet<Digest>,
    /// The declarations that hold the opening in the first plan that did not write it
    /// (WP-1054). In a later one the movers above stay too.
    pub holders: Vec<Holding>,
}

/// A declaration that stays in the opening, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Holding {
    pub key: Option<Digest>,
    pub name: String,
    /// Where the text of the opening has it.
    pub lo: u64,
    /// The rule of the plan as the census writes it, or why the unit has no key.
    pub why: String,
    /// The first entity that it stays for.
    pub through: Option<String>,
}

impl Holding {
    /// It stays only because another declaration does.
    fn follows(&self) -> bool {
        self.why.starts_with("S7:") || self.why.starts_with("PhysicalFriend:")
    }

    fn all(table: &Physical, (file, open): (&[u8], u64), stays: &[StayWhy]) -> Vec<Self> {
        let holders = table.holders.get(file).and_then(|of| of.get(&open));
        let holding = holders.into_iter().flatten().map(|holder| {
            let (name, cause) = holder.unkeyed.clone();
            let Some(key) = holder.key else {
                return Self { key: None, name, lo: holder.lo, why: cause, through: None };
            };
            let why = stays.iter().find(|why| why.key == key);
            let through = why.and_then(|why| why.via.first()).map(|(of, name)| {
                Some(name).filter(|name| !name.is_empty()).cloned().unwrap_or(of.to_string())
            });
            Self {
                key: Some(key),
                name: table.label(&key).map_or_else(|| key.to_string(), ToOwned::to_owned),
                lo: holder.lo,
                why: crate::migrate_run::census::label(why, false),
                through,
            }
        });
        let mut all: Vec<_> = holding.collect();
        // Those that one `#include` writes have one place.
        all.sort_by(|a, b| {
            let order = |of: &Self| (of.key.is_some(), of.follows(), of.lo);
            order(a).cmp(&order(b)).then_with(|| (&a.name, a.key).cmp(&(&b.name, b.key)))
        });
        all
    }
}

impl Gap {
    /// What the planner says of the opening, in its own words.
    pub fn message(&self) -> String {
        let said: BTreeSet<_> = self.said.iter().map(|(_, said)| &**said).collect();
        said.into_iter().collect::<Vec<_>>().join("; ")
    }

    /// The same without the numbers of declarations, which differ between readers.
    pub fn reasons(&self) -> BTreeSet<&str> {
        self.said.iter().map(|(why, _)| &**why).collect()
    }
}

/// The gaps of a run by file and first byte.
pub(super) type Gaps = BTreeMap<(Vec<u8>, u64), Gap>;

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
            let notes: Vec<_> = c.notes.iter().map(|n| String::from_utf8_lossy(n)).collect();
            let mut said = c.reason.name().to_owned();
            if !notes.is_empty() {
                let _ = write!(said, ": {}", notes.join("; "));
            }
            let path = &edits.files[c.file as usize].path;
            if !self.0.contains_key(path) {
                self.0.insert(path.clone(), BTreeMap::new());
            }
            let named = c.subjects.iter().copied();
            match self.0.get_mut(path).unwrap().entry(c.lo) {
                Entry::Vacant(new) => {
                    new.insert(Refused { why, said, named: named.collect() });
                }
                Entry::Occupied(mut old) => {
                    let old = old.get_mut();
                    old.named.extend(named);
                    if (&why, &said) < (&old.why, &old.said) {
                        (old.why, old.said) = (why, said);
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

    /// The gaps for the report of the judged control.
    pub(super) fn gaps(&self, table: &Physical) -> Value {
        let gaps = self.gaps.iter().map(|((path, lo), gap)| {
            let movers = gap.movers.iter().map(|key| {
                let name = table.label(key).map_or_else(|| key.to_string(), ToOwned::to_owned);
                json_obj(vec![("key", Value::Str(key.to_string())), ("name", Value::Str(name))])
            });
            json_obj(vec![
                ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                ("lo", json_u64(*lo)),
                ("said", Value::Str(gap.message())),
                ("movers", Value::Array(movers.collect())),
            ])
        });
        Value::Array(gaps.collect())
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
        (table, stays): (&Physical, &[StayWhy]),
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
        let (mut unwritten, mut origins) = (BTreeMap::new(), BTreeMap::new());
        let (mut gaps, mut opened) = (Vec::new(), BTreeMap::new());
        for opening in openings {
            for (key, held) in self.held(&opening, &moved) {
                let at = held.at.clone();
                let (path, lo, ..) = coordinates(&at);
                let said = (held.reason.clone(), held.said.clone());
                opened.insert((path.to_vec(), lo), opening.root.open);
                gaps.push(((path.to_vec(), lo), said, key));
                origins.entry(at).or_insert_with(BTreeSet::new).extend(&opening.units);
                unwritten.entry(key).or_insert(held);
            }
        }
        if unwritten.is_empty() {
            return Ok(false);
        }
        let name = |key: &Digest| table.label(key).unwrap_or_default().to_owned();
        let judged = basis.args.judged_control;
        let pins = if judged {
            Pins::Exactly(self.trace.pins_with(unwritten.keys().copied()))
        } else {
            Pins::Add(self.pins.iter().chain(unwritten.keys()).copied().collect())
        };
        let Some(refold) = basis.refold else { return Ok(false) };
        let (follows, refused) = match refold(&pins) {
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
            // With `--back-out` units stay without a line, as they do after a
            // rejection. In a plan that looks past a collision others stay that no
            // one asked for, and an opening can be refused for them alone.
            if judged && !basis.args.back_out && self.trace.past.plans == 0 {
                for (at, said, key) in gaps {
                    let open = opened.get(&at).copied();
                    let gap = self.trace.gaps.entry(at).or_insert_with_key(|(path, _)| {
                        let of = open.map(|open| Holding::all(table, (path, open), stays));
                        Gap { holders: of.unwrap_or_default(), ..Gap::default() }
                    });
                    gap.said.insert(said);
                    gap.movers.insert(key);
                }
            }
            // The ladder loop has the rule too, and no ledger of holds.
            if judged {
                let keys = unwritten.iter().map(|(key, held)| (key, cause(&held.reason)));
                let hold = holds::StayHold::new(basis.round + 1, keys, &follows, table);
                let place = |(at, units)| {
                    let (path, lo, ..) = coordinates(&at);
                    ((path.to_vec(), lo), units)
                };
                let hold = hold.openings("opening", origins.into_iter().map(place).collect());
                self.trace.run.push(hold, basis.tracks)?;
            } else {
                let causes = unwritten.iter().map(|(&key, held)| (key, cause(&held.reason)));
                self.trace.causes.extend(causes);
                self.trace.follows.extend(follows.into_iter().map(|(key, (_, of))| (key, of)));
            }
            for (key, held) in unwritten {
                let reason = cause(&held.reason);
                let _ = writeln!(self.explain, "adopted\t{key}\topening\t0\t{reason}\tunit");
                self.pins.insert(key);
            }
        }
        Ok(kept)
    }

    /// The movers of this opening that have to stay, as another opening of each
    /// is written. The first time that is only those that the refusal names, if
    /// it does not name every mover and each of them has such an opening. One
    /// that has none would keep back what is tied to it, which moves as it is.
    fn held(&mut self, opening: &Unwritten, moved: &BTreeSet<Digest>) -> Vec<(Digest, Held)> {
        // The planner writes or refuses each opening that holds a mover. The
        // exception is an opening that a macro's body writes: if the body
        // cannot be edited, the fold keeps its units (`unwritable_opening`). An
        // opening without a refusal would be left to the judgment.
        let Some(refused) = self.refusals.of(opening) else { return Vec::new() };
        let movers = &opening.units;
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
        let held = || Held {
            at: opening.at(),
            reason: refused.why.clone(),
            said: refused.said.clone(),
            named: named_only,
        };
        stay.iter().map(|&key| (key, held())).collect()
    }
}

/// Why a mover stays, in the pins and in the ledger of holds.
fn cause(reason: &str) -> String {
    format!("unwritten_opening:{reason}")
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

/// How many openings are not written in a judged run and keep movers back that no
/// line of the steps file names, and these movers, for the summary.
pub(in super::super) fn summary(ladders: Option<&Value>) -> [(String, Value); 2] {
    let gaps = ladders.and_then(|l| l.get("judged_control")?.get(GAPS)?.as_array());
    let gaps = gaps.unwrap_or_default();
    let movers = gaps.iter().filter_map(|gap| gap.get("movers")?.as_array()).flatten();
    let word = |mover: &Value, key| mover.get(key).and_then(Value::as_str).map(ToOwned::to_owned);
    let movers: BTreeSet<_> = movers.map(|m| (word(m, "name"), word(m, "key"))).collect();
    let names = movers.into_iter().filter_map(|(name, _)| name).map(Value::Str).collect();
    [(GAPS.into(), json_u64(gaps.len() as u64)), (KEPT.into(), Value::Array(names))]
}

/// The field of the control's report that has the gaps, and that of the summary with
/// their number.
pub(super) const GAPS: &str = "openings_not_written";
const KEPT: &str = "openings_not_written_movers";

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-1054: a unit without a key holds an opening under its own name, and what holds it
    /// is why it has no key.
    #[test]
    fn wp1054_a_holder_without_a_key_is_told_by_name_and_cause() {
        let [name, cause] = ["legacy::rf", "indeterminate"].map(str::to_owned);
        let holder =
            slip_reduce::fold::Holder { lo: 44, key: None, unkeyed: (name.clone(), cause.clone()) };
        let holders = BTreeMap::from([(b"/x.h".to_vec(), BTreeMap::from([(0, [holder].into())]))]);
        let mut table = Physical::default();
        table.holders = holders;
        let told = Holding { key: None, name, lo: 44, why: cause, through: None };
        assert_eq!(Holding::all(&table, (b"/x.h", 0), &[]), [told]);
    }

    /// A shard with one claim of the golden one, changed to these words.
    fn claim(stance: Stance, reason: Reason, note: Option<&str>, subject: u8) -> Shard {
        let raw = include_bytes!("../../../../slip_model/tests/golden/shard-edits.json");
        let mut shard = Shard::from_json(&slip_model::json::parse(raw).unwrap()).unwrap();
        let claims = &mut shard.edits.as_mut().unwrap().claims;
        claims.truncate(1);
        let claim = &mut claims[0];
        (claim.stance, claim.reason) = (stance, reason);
        claim.notes = note.into_iter().map(|note| note.as_bytes().to_vec()).collect();
        claim.subjects = vec![Digest([subject; 32])];
        shard
    }

    /// What the refusals say at the opening of these claims.
    fn refused(order: [&Shard; 3]) -> Refused {
        let edits = order[0].edits.as_ref().unwrap();
        let claim = &edits.claims[0];
        let mut refusals = Refusals::default();
        for shard in order {
            refusals.observe(shard);
        }
        let path = &edits.files[claim.file as usize].path;
        refusals.0.get_mut(path).unwrap().remove(&claim.lo).unwrap()
    }

    /// Spec §2.2, WP-726. What another claim says at an opening is no refusal,
    /// and the reasons of two readers do not depend on their order.
    #[test]
    fn only_a_refusal_says_why_an_opening_is_not_written() {
        let kept = claim(Stance::Keep, Reason::Crossing, None, 1);
        let split = claim(Stance::Refuse, Reason::StayNotHonoured, None, 2);
        let body = claim(Stance::Refuse, Reason::MacroBody, None, 3);
        for order in [[&kept, &split, &body], [&body, &split, &kept]] {
            let refused = refused(order);
            assert_eq!(refused.why, "macro_body");
            assert_eq!(refused.named, BTreeSet::from([Digest([2; 32]), Digest([3; 32])]));
        }
    }

    /// Spec §2.2, WP-726. The certificate's note can name a declaration by its
    /// number, which another reader or a changed file makes another. The reason
    /// has only the word before the first bracket or blank.
    #[test]
    fn the_reason_of_a_refusal_has_no_number_of_a_declaration() {
        let word = "anonymous_projection:";
        for (name, [one, two]) in [
            (
                "DirectivePairs",
                ["(DuplicateDirective(DeclId(17)))", "(OverlappingNominee(DeclId(9)))"],
            ),
            ("DirectiveRespelling", ["(PairDirective(DeclId(17)))", "(WrongTarget(DeclId(9)))"]),
            ("NoEvidence", [" at DeclId(17)", " at DeclId(9)"]),
        ] {
            let refusal = |note: &str, subject| {
                let note = [word, name, note].concat();
                claim(Stance::Refuse, Reason::StayNotHonoured, Some(&note), subject)
            };
            let (one, two) = (refusal(one, 1), refusal(two, 2));
            for order in [[&one, &one, &one], [&two, &two, &two], [&one, &two, &one]] {
                assert_eq!(refused(order).why, format!("stay_not_honoured:{word}{name}"));
            }
        }
    }
}
