//! Names written in a macro argument (tier 1; `spec/migrate.md` §11.8,
//! `spec/landed/migrate/WP-366.md`; design macro-sites §1.3, package A1).
//!
//! A written token in argument text reaches the parser once per use of its
//! parameter: each such *landing* is a row of its own, and every row of one
//! name whose whole written range is the same argument bytes
//! ([`super::rows::Row::landing`]) is a landing of one claim site. This module
//! reads what each landing's own chain shows, from Kiln's preprocessing record
//! and nothing else ([`chain`]), and combines the landings of one site in one
//! observer into one claim ([`combine`], §11.8 rules 1 to 4).
//!
//! **No completeness claim.** A1 reads the hops of the rows Kiln gave: an
//! argument copy that is no row (a use of the parameter in a macro the row's
//! own chain does not pass through, a declaring use) is not seen here. It is
//! the judge's: verify parses every observer of the edited bytes again and
//! compares every unit, so such a copy is compared where it lands. The forward
//! record that closes this (Kiln's `fates`) is package A3.

use std::collections::BTreeSet;

use slip_kiln::Unit;
use slip_kiln::kiln::pp::{ExpFlags, Origin, ParamUse, RecordFlags};
use slip_kiln::kiln::source::Loc;

/// Bound on the hops of one token's chain (each is to an older entry).
const MAX_HOPS: usize = 1 << 12;

/// Why a landing's chain refuses the site (design macro-sites §1.3, §8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Fault {
    /// A parameter the token is substituted for is a `##` operand in some use
    /// (`refuse(pasted)`; over-refuses a token interior to the argument until
    /// A3: `m4.rq.t1.paste_hop`).
    PasteHop,
    /// A parameter the token is substituted for is used inside `__VA_OPT__`
    /// (`refuse(crossing)`, cause `va_opt`).
    VaOpt,
    /// The record does not show the chain whole: a regrouped invocation, an
    /// origin Kiln does not know, an incomplete record, or no record
    /// (`refuse(crossing)`, cause `record_gap`).
    RecordGap,
}

impl Fault {
    /// The cause's name, in notes and counters.
    pub(super) fn name(self) -> &'static str {
        match self {
            Fault::PasteHop => "paste_hop",
            Fault::VaOpt => "va_opt",
            Fault::RecordGap => "record_gap",
        }
    }
}

/// The record gaps under which an expansion chain is not shown whole: a
/// restored or imported state, exhausted location space, a truncated record.
/// (`SHADOW_INCOMPLETE` is about directive reads, not expansions.)
const GAPS: [RecordFlags; 4] = [
    RecordFlags::RESTORED,
    RecordFlags::IMPORTED,
    RecordFlags::LOC_SPACE_EXHAUSTED,
    RecordFlags::TRUNCATED,
];

/// The chain of the token at `loc` from where the parser received it back to
/// its bytes in a file (`PpRecord::origin`, one `Origin::Arg` hop per
/// substitution), and at each hop every use of that parameter in that
/// definition (`PpRecord::param_uses`). `Ok` holds the names of the macros
/// that stringize a parameter on the chain (the claim's `stringized <macro>`
/// notes); a `##` use, a `__VA_OPT__` use, or a chain the record does not show
/// whole is `Err`.
pub(super) fn chain(unit: &Unit<'_>, loc: Loc) -> Result<BTreeSet<Vec<u8>>, Fault> {
    let Some(pp) = unit.pp_record() else { return Err(Fault::RecordGap) };
    let gaps = pp.gaps();
    if GAPS.iter().any(|&g| gaps.contains(g)) {
        return Err(Fault::RecordGap);
    }
    let sm = unit.sm();
    let symbols = unit.ast().symbols();
    let mut stringized = BTreeSet::new();
    let mut fault: Option<Fault> = None;
    let mut at = loc;
    for hop in 0..MAX_HOPS {
        match pp.origin(sm, at) {
            Origin::File(_) if hop > 0 => {
                return match fault {
                    Some(f) => Err(f),
                    None => Ok(stringized),
                };
            }
            Origin::Arg { exp, arg, from, .. } => {
                if pp.flags(exp).contains(ExpFlags::REGROUPED) {
                    return Err(Fault::RecordGap);
                }
                let def = pp.exp(exp).def;
                for u in pp.param_uses(def, arg as usize) {
                    let f = match u.kind {
                        ParamUse::PasteOperand => Some(Fault::PasteHop),
                        _ if u.in_va_opt => Some(Fault::VaOpt),
                        ParamUse::Stringized => {
                            let name = symbols.as_str(pp.def(def).def.name());
                            stringized.insert(name.as_bytes().to_vec());
                            None
                        }
                        ParamUse::Plain => None,
                    };
                    if let Some(f) = f {
                        fault = Some(fault.map_or(f, |g| g.min(f)));
                    }
                }
                at = from;
            }
            _ => return Err(Fault::RecordGap),
        }
    }
    Err(Fault::RecordGap)
}

/// What one landing wants at its site, before the landings are combined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Want<S> {
    /// Class L, O, A or T with no edit of its own: never edited (§11.8 rule 1).
    Never,
    /// The landing's own claim (`keep`, `replace` or `refuse`).
    Claim(S),
}

/// The combination of the landings of one site in one observer (§11.8; design
/// macro-sites §1.3 rules 1 to 4), over abstract stances so the rule can be
/// pinned on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Combined<P> {
    /// No landing makes a claim (every one class L, O or A, never edited).
    Nothing,
    /// Some landing refuses: the first refusal's reason, every refusal's pins.
    /// `through`: no landing refuses on its own, but the landings combine to a
    /// `replace` that writes through a guarded landing (a keep raised by rule
    /// 3), and every guarded landing refuses.
    Refused { through: bool },
    /// Every claiming landing keeps.
    Keep,
    /// Every landing that claims writes these pieces at the written rung (rule
    /// 2), or every landing writes them rooted (rule 3: `rooted` true).
    Replace { pieces: P, rooted: bool },
    /// Rule 1 (a never-edited landing beside an edit) or rule 4 (the rooted
    /// spellings differ): `refuse(uses_disagree)`.
    Disagree,
}

/// One landing as [`combine`] reads it.
#[derive(Clone, Debug)]
pub(super) struct Vote<P> {
    /// What the landing wants: never edited, or its own stance.
    pub(super) want: Want<Stance<P>>,
    /// The landing's rooted spelling (rung 3, toward its own found view), when
    /// one could be written; asked only when the landings differ.
    pub(super) rooted: Option<P>,
    /// Its own chain or class refuses it should the claim write through it
    /// (a `##` hop, `__VA_OPT__`, a record gap, class D at tier 1).
    pub(super) guarded: bool,
}

/// A landing's own stance, abstracted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Stance<P> {
    Keep,
    Refuse,
    Replace(P),
}

/// §11.8 rules 1 to 4 over the landings of one site. A `replace` writes
/// through every claiming landing, so it stands only when no landing is
/// guarded: every landing written through passes its own checks, whichever
/// rule raised it.
///
/// `body`: the site is replacement-list text (tier 2, design macro-sites
/// §1.4): rule 2 does not apply, so an edit is always the rooted spelling
/// (rule 3); a relative spelling is right in one expansion's context and
/// wrong in the next (proof `b2`).
pub(super) fn combine<P: Clone + PartialEq>(votes: &[Vote<P>], body: bool) -> Combined<P> {
    match rules(votes, body) {
        Combined::Replace { .. }
            if votes.iter().any(|v| v.guarded && matches!(v.want, Want::Claim(_))) =>
        {
            Combined::Refused { through: true }
        }
        c => c,
    }
}

/// Rules 1 to 4, before the guards of the landings written through; rule 2
/// only when `body` is false.
fn rules<P: Clone + PartialEq>(votes: &[Vote<P>], body: bool) -> Combined<P> {
    let claims: Vec<&Stance<P>> = votes
        .iter()
        .filter_map(|v| match &v.want {
            Want::Never => None,
            Want::Claim(s) => Some(s),
        })
        .collect();
    if claims.iter().any(|s| matches!(s, Stance::Refuse)) {
        return Combined::Refused { through: false };
    }
    let never = claims.len() < votes.len();
    let edits: Vec<&P> = claims
        .iter()
        .filter_map(|s| match s {
            Stance::Replace(p) => Some(p),
            Stance::Keep | Stance::Refuse => None,
        })
        .collect();
    let Some(&first) = edits.first() else {
        return if claims.is_empty() { Combined::Nothing } else { Combined::Keep };
    };
    // Rule 1: a landing that is never edited (a local, an operator, an ADL
    // call, a declaring tag) beside one that edits.
    if never {
        return Combined::Disagree;
    }
    // Rule 2: every landing writes the same bytes (tiers 0 and 1).
    if !body && edits.len() == claims.len() && edits.iter().all(|&p| p == first) {
        return Combined::Replace { pieces: first.clone(), rooted: false };
    }
    // Rule 3: every landing raised to rung 3.
    let rooted: Option<Vec<&P>> = votes.iter().map(|v| v.rooted.as_ref()).collect();
    if let Some(rooted) = rooted
        && let Some(&r0) = rooted.first()
        && rooted.iter().all(|&p| p == r0)
    {
        return Combined::Replace { pieces: r0.clone(), rooted: true };
    }
    // Rule 4.
    Combined::Disagree
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(want: Want<Stance<u8>>, rooted: Option<u8>) -> Vote<u8> {
        Vote { want, rooted, guarded: false }
    }

    /// A landing whose chain or class refuses it should it be written.
    fn g(want: Want<Stance<u8>>, rooted: Option<u8>) -> Vote<u8> {
        Vote { want, rooted, guarded: true }
    }

    // §11.8 rules 1 to 4 (design macro-sites §1.3).
    #[test]
    fn rq_t1_combine_rules() {
        use Stance::{Keep, Refuse, Replace};
        let c = |w: Vec<Vote<u8>>| combine(&w, false);
        // Only never-edited landings: no claim.
        assert_eq!(c(vec![v(Want::Never, None), v(Want::Never, None)]), Combined::Nothing);
        // Rule 1.
        assert_eq!(c(vec![v(Want::Never, None), v(Want::Claim(Keep), None)]), Combined::Keep);
        assert_eq!(
            c(vec![v(Want::Never, Some(1)), v(Want::Claim(Replace(1)), Some(1))]),
            Combined::Disagree
        );
        // A refusal wins.
        assert_eq!(
            c(vec![v(Want::Claim(Refuse), None), v(Want::Claim(Replace(1)), Some(1))]),
            Combined::Refused { through: false }
        );
        // Rule 2.
        assert_eq!(
            c(vec![v(Want::Claim(Replace(2)), None), v(Want::Claim(Replace(2)), None)]),
            Combined::Replace { pieces: 2, rooted: false }
        );
        assert_eq!(c(vec![v(Want::Claim(Keep), None), v(Want::Claim(Keep), None)]), Combined::Keep);
        // Rule 3: a keep and an edit, or two edits, that agree rooted.
        assert_eq!(
            c(vec![v(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Replace { pieces: 3, rooted: true }
        );
        assert_eq!(
            c(vec![v(Want::Claim(Replace(1)), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Replace { pieces: 3, rooted: true }
        );
        // Rule 4: they differ rooted, or one cannot be rooted.
        assert_eq!(
            c(vec![v(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(4))]),
            Combined::Disagree
        );
        assert_eq!(
            c(vec![v(Want::Claim(Keep), None), v(Want::Claim(Replace(2)), Some(2))]),
            Combined::Disagree
        );
    }

    // Every landing a `replace` writes through passes its own guard, whichever
    // rule raised it (review of WP-366, F1): a guarded keep refuses the site
    // when rule 3 would raise it, and only then.
    #[test]
    fn rq_t1_combine_guards_every_landing_written() {
        use Stance::{Keep, Replace};
        let c = |w: Vec<Vote<u8>>| combine(&w, false);
        // Rule 3 raises a guarded keep: refused through it.
        assert_eq!(
            c(vec![g(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { through: true }
        );
        // In either order, and with a guarded edit that rule 3 raises too.
        assert_eq!(
            c(vec![v(Want::Claim(Replace(1)), Some(3)), g(Want::Claim(Keep), Some(3))]),
            Combined::Refused { through: true }
        );
        assert_eq!(
            c(vec![v(Want::Claim(Replace(1)), Some(3)), g(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { through: true }
        );
        // Rule 2 writes through every landing as well.
        assert_eq!(
            c(vec![g(Want::Claim(Replace(2)), None), v(Want::Claim(Replace(2)), None)]),
            Combined::Refused { through: true }
        );
        // Nothing written: a guarded keep is no refusal.
        assert_eq!(c(vec![g(Want::Claim(Keep), None), v(Want::Claim(Keep), None)]), Combined::Keep);
        assert_eq!(c(vec![g(Want::Claim(Keep), Some(3))]), Combined::Keep);
        // Rules 1 and 4 write nothing either.
        assert_eq!(
            c(vec![
                v(Want::Never, None),
                g(Want::Claim(Keep), None),
                v(Want::Claim(Replace(2)), Some(2))
            ]),
            Combined::Disagree
        );
        assert_eq!(
            c(vec![g(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(4))]),
            Combined::Disagree
        );
    }

    // Tier 2 (design macro-sites §1.4): rule 1, then always rung 3. Two
    // landings that write the same relative bytes are still raised to rung 3,
    // and one that cannot be rooted makes them disagree.
    #[test]
    fn rq_t2_combine_always_rooted() {
        use Stance::{Keep, Refuse, Replace};
        let c = |w: Vec<Vote<u8>>| combine(&w, true);
        assert_eq!(
            c(vec![v(Want::Claim(Keep), Some(3)), v(Want::Claim(Keep), None)]),
            Combined::Keep
        );
        assert_eq!(
            c(vec![v(Want::Claim(Replace(2)), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Replace { pieces: 3, rooted: true }
        );
        assert_eq!(
            c(vec![v(Want::Claim(Replace(2)), Some(3)), v(Want::Claim(Replace(2)), None)]),
            Combined::Disagree
        );
        assert_eq!(c(vec![v(Want::Claim(Replace(2)), None)]), Combined::Disagree);
        assert_eq!(
            c(vec![v(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(4))]),
            Combined::Disagree
        );
        assert_eq!(
            c(vec![v(Want::Never, Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Disagree
        );
        assert_eq!(
            c(vec![v(Want::Claim(Refuse), None), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { through: false }
        );
        assert_eq!(
            c(vec![g(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { through: true }
        );
    }
}
