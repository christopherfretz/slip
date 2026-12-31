//! Names written in a macro argument (tier 1; `spec/migrate.md` §11.8,
//! `spec/landed/migrate/WP-366.md`, `spec/landed/migrate/WP-374.md`; design
//! macro-sites §1.3, packages A1 and A3).
//!
//! A written token in argument text reaches the parser once per use of its
//! parameter: each such *landing* is a row of its own, and every row of one
//! name whose whole written range is the same argument bytes
//! ([`super::rows::Row::landing`]) is a landing of one claim site. The site's
//! complete account is Kiln's forward record (`PpRecord::fates`, read in
//! [`crate::relocate::fates`] and checked per site in `claims.rs`): every
//! delivered copy is a row of this name at this site (C), and no copy is
//! pasted, invoked, consumed by a directive or unrecorded (P). This module
//! reads what each landing's own chain shows of `__VA_OPT__` ([`chain`]: the
//! fates list a `__VA_OPT__` use as delivered or dropped, not as such), and
//! combines the landings of one site in one observer into one claim
//! ([`combine`], §11.8 rules 1 to 4).

use slip_kiln::Unit;
use slip_kiln::kiln::pp::Origin;
use slip_kiln::kiln::source::Loc;

/// Bound on the hops of one token's chain (each is to an older entry).
const MAX_HOPS: usize = 1 << 12;

/// Why a landing's own chain refuses the site (design macro-sites §1.3, §8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Fault {
    /// A parameter the token is substituted for is used inside `__VA_OPT__`
    /// (`refuse(crossing)`, cause `va_opt`).
    VaOpt,
    /// The chain does not reach the file through argument hops, or there is
    /// no record (`refuse(crossing)`, cause `record_gap`).
    RecordGap,
}

impl Fault {
    /// The cause's name, in notes and counters.
    pub(super) fn name(self) -> &'static str {
        match self {
            Fault::VaOpt => "va_opt",
            Fault::RecordGap => "record_gap",
        }
    }
}

/// The chain of the token at `loc` from where the parser received it back to
/// its bytes in a file (`PpRecord::origin`, one `Origin::Arg` hop per
/// substitution), and at each hop every use of that parameter in that
/// definition (`PpRecord::param_uses`): a use inside `__VA_OPT__` is
/// [`Fault::VaOpt`]. Paste edges, stringized copies, invocations and record
/// gaps are the site's fates, not this chain's.
pub(super) fn chain(unit: &Unit<'_>, loc: Loc) -> Result<(), Fault> {
    let Some(pp) = unit.pp_record() else { return Err(Fault::RecordGap) };
    let sm = unit.sm();
    let mut va_opt = false;
    let mut at = loc;
    for hop in 0..MAX_HOPS {
        match pp.origin(sm, at) {
            Origin::File(_) if hop > 0 => {
                return if va_opt { Err(Fault::VaOpt) } else { Ok(()) };
            }
            Origin::Arg { exp, arg, from, .. } => {
                let def = pp.exp(exp).def;
                va_opt |= pp.param_uses(def, arg as usize).into_iter().any(|u| u.in_va_opt);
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
    /// The site is refused, `by` whom.
    Refused { by: By },
    /// Every claiming landing keeps.
    Keep,
    /// Every landing that claims writes these pieces at the written rung (rule
    /// 2), or every landing writes them rooted (rule 3: `rooted` true).
    Replace { pieces: P, rooted: bool },
    /// Rule 1 (a never-edited landing beside an edit) or rule 4 (the rooted
    /// spellings differ): `refuse(uses_disagree)`.
    Disagree,
}

/// Who refuses a site ([`Combined::Refused`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum By {
    /// Some landing refuses on its own: the first refusal's reason, every
    /// refusal's pins.
    Own,
    /// No landing refuses on its own, but the landings combine to a `replace`
    /// that writes through a guarded landing (a keep raised by rule 3), and
    /// every guarded landing refuses.
    Through,
    /// The landings combine to a `replace` that no landing's guard refuses,
    /// and the site's own account refuses it (WP-374: a copy that is no row
    /// of this name here, or one pasted, invoked, consumed by a directive or
    /// unrecorded).
    Site,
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
    /// (`__VA_OPT__`, a chain that does not reach the file, class D at tier 1).
    pub(super) guarded: bool,
}

/// A landing's own stance, abstracted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Stance<P> {
    Keep,
    Refuse,
    Replace(P),
}

/// The two inputs of [`combine`] besides the votes, orthogonal (WP-373
/// merged with WP-374).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Shape {
    /// The site is replacement-list text (tier 2, design macro-sites §1.4):
    /// rule 2 does not apply, so an edit is always the rooted spelling (rule
    /// 3); a relative spelling is right in one expansion's context and wrong
    /// in the next (proof `b2`).
    pub(super) body: bool,
    /// The site's own account (Kiln's fates, §1.2 (C), (P), (S)) refuses a
    /// write of its tokens.
    pub(super) site_guarded: bool,
}

/// What a landing writes. [`combine`] asks only whether the edits are one.
pub(super) trait Edit: Clone + PartialEq {
    /// This edit and `other` as one, if they write the same bytes.
    fn join(&self, other: &Self) -> Option<Self>;
}

/// All of `edits` as one edit, if they write the same bytes.
pub(super) fn joined<'a, P: Edit + 'a>(mut edits: impl Iterator<Item = &'a P>) -> Option<P> {
    let first = edits.next()?.clone();
    edits.try_fold(first, |one, edit| if one == *edit { Some(one) } else { one.join(edit) })
}

/// §11.8 rules 1 to 4 over the landings of one site. A `replace` writes
/// through every claiming landing, so it stands only when no landing is
/// guarded: every landing written through passes its own checks, whichever
/// rule raised it. It writes every copy of the site's tokens as well, so it
/// stands only when the site is not guarded (`shape.site_guarded`: §1.2
/// (C), (P) from Kiln's fates, at tier 1 or tier 2). A `keep`, rule 1 and
/// rule 4 write nothing. `shape.body` (tier 2) only takes rule 2 away.
pub(super) fn combine<P: Edit>(votes: &[Vote<P>], shape: Shape) -> Combined<P> {
    match rules(votes, shape.body) {
        Combined::Replace { .. }
            if votes.iter().any(|v| v.guarded && matches!(v.want, Want::Claim(_))) =>
        {
            Combined::Refused { by: By::Through }
        }
        Combined::Replace { .. } if shape.site_guarded => Combined::Refused { by: By::Site },
        c => c,
    }
}

/// Rules 1 to 4, before the guards of the landings written through; rule 2
/// only when `body` is false.
fn rules<P: Edit>(votes: &[Vote<P>], body: bool) -> Combined<P> {
    let claims: Vec<&Stance<P>> = votes
        .iter()
        .filter_map(|v| match &v.want {
            Want::Never => None,
            Want::Claim(s) => Some(s),
        })
        .collect();
    if claims.iter().any(|s| matches!(s, Stance::Refuse)) {
        return Combined::Refused { by: By::Own };
    }
    let never = claims.len() < votes.len();
    let edits: Vec<&P> = claims
        .iter()
        .filter_map(|s| match s {
            Stance::Replace(p) => Some(p),
            Stance::Keep | Stance::Refuse => None,
        })
        .collect();
    if edits.is_empty() {
        return if claims.is_empty() { Combined::Nothing } else { Combined::Keep };
    }
    // Rule 1: a landing that is never edited (a local, an operator, an ADL
    // call, a declaring tag) beside one that edits.
    if never {
        return Combined::Disagree;
    }
    // Rule 2: every landing writes the same bytes (tiers 0 and 1).
    if !body
        && edits.len() == claims.len()
        && let Some(pieces) = joined(edits.into_iter())
    {
        return Combined::Replace { pieces, rooted: false };
    }
    // Rule 3: every landing raised to rung 3.
    let rooted: Option<Vec<&P>> = votes.iter().map(|v| v.rooted.as_ref()).collect();
    if let Some(rooted) = rooted
        && let Some(pieces) = joined(rooted.into_iter())
    {
        return Combined::Replace { pieces, rooted: true };
    }
    // Rule 4.
    Combined::Disagree
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Edit for u8 {
        fn join(&self, other: &Self) -> Option<Self> {
            (self == other).then_some(*self)
        }
    }

    /// A tier-1 site whose fates refuse a write.
    const SITE: Shape = Shape { body: false, site_guarded: true };
    /// A tier-2 site whose fates admit a write.
    const BODY: Shape = Shape { body: true, site_guarded: false };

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
        let c = |w: Vec<Vote<u8>>| combine(&w, Shape::default());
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
            Combined::Refused { by: By::Own }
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
        let c = |w: Vec<Vote<u8>>| combine(&w, Shape::default());
        // Rule 3 raises a guarded keep: refused through it.
        assert_eq!(
            c(vec![g(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { by: By::Through }
        );
        // In either order, and with a guarded edit that rule 3 raises too.
        assert_eq!(
            c(vec![v(Want::Claim(Replace(1)), Some(3)), g(Want::Claim(Keep), Some(3))]),
            Combined::Refused { by: By::Through }
        );
        assert_eq!(
            c(vec![v(Want::Claim(Replace(1)), Some(3)), g(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { by: By::Through }
        );
        // Rule 2 writes through every landing as well.
        assert_eq!(
            c(vec![g(Want::Claim(Replace(2)), None), v(Want::Claim(Replace(2)), None)]),
            Combined::Refused { by: By::Through }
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
        let c = |w: Vec<Vote<u8>>| combine(&w, BODY);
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
            Combined::Refused { by: By::Own }
        );
        assert_eq!(
            c(vec![g(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { by: By::Through }
        );
    }

    // WP-373 merged with WP-374: the two inputs are orthogonal. A guarded
    // body site refuses every `replace` by the site, as a tier-1 site does,
    // and still never takes rule 2; a landing's own guard is named first.
    #[test]
    fn rq_t2_combine_body_site_guard() {
        use Stance::{Keep, Refuse, Replace};
        let both = Shape { body: true, site_guarded: true };
        let s = |w: Vec<Vote<u8>>| combine(&w, both);
        let site = Combined::Refused { by: By::Site };
        // Rule 3 writes: refused by the site.
        assert_eq!(
            s(vec![v(Want::Claim(Replace(2)), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            site
        );
        // No rule 2 at tier 2: unrooted is rule 4 whatever the site says.
        assert_eq!(s(vec![v(Want::Claim(Replace(2)), None)]), Combined::Disagree);
        assert_eq!(s(vec![v(Want::Claim(Keep), None)]), Combined::Keep);
        assert_eq!(
            s(vec![v(Want::Claim(Refuse), None), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { by: By::Own }
        );
        assert_eq!(
            s(vec![g(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { by: By::Through }
        );
    }

    // WP-374 (design macro-sites §1.2 (C), (P), §6 A3): a site whose fates
    // refuse refuses every `replace` the landings combine to, by rule 2 or
    // rule 3, and nothing that writes nothing. A landing's own guard is named
    // first.
    #[test]
    fn rq_t1_combine_site_guard_refuses_every_write() {
        use Stance::{Keep, Refuse, Replace};
        let s = |w: Vec<Vote<u8>>| combine(&w, SITE);
        let site = Combined::Refused { by: By::Site };
        // Rule 2 and rule 3 write: refused by the site.
        assert_eq!(s(vec![v(Want::Claim(Replace(2)), None)]), site);
        assert_eq!(
            s(vec![v(Want::Claim(Replace(2)), None), v(Want::Claim(Replace(2)), None)]),
            site
        );
        assert_eq!(
            s(vec![v(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            site
        );
        // A keep, rules 1 and 4, no claim, and a landing's own refusal write
        // nothing new: as without the site's guard.
        assert_eq!(s(vec![v(Want::Claim(Keep), None)]), Combined::Keep);
        assert_eq!(s(vec![v(Want::Never, None)]), Combined::Nothing);
        assert_eq!(
            s(vec![v(Want::Never, None), v(Want::Claim(Replace(2)), Some(2))]),
            Combined::Disagree
        );
        assert_eq!(
            s(vec![v(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(4))]),
            Combined::Disagree
        );
        assert_eq!(
            s(vec![v(Want::Claim(Refuse), None), v(Want::Claim(Replace(2)), None)]),
            Combined::Refused { by: By::Own }
        );
        // A guarded landing written through is named before the site.
        assert_eq!(
            s(vec![g(Want::Claim(Keep), Some(3)), v(Want::Claim(Replace(2)), Some(3))]),
            Combined::Refused { by: By::Through }
        );
    }
}
