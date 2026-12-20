//! The outcome of one site (`spec/edits.md` §5.4's first table), from its
//! collapsed claims after §5.2's treatment of unselected subjects.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::edits::{InsertStance, MacroSite, Reason, Stance, TokenRange};
use slip_model::editset::Cause;
use slip_model::force::Rung;

use crate::records::{
    ClaimVal, ISite, KPiece, PinVal, Sample, Site, insert_variant, least_macro, union, variant,
};

/// What the table makes of a site.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// A candidate edit.
    Live {
        pieces: Vec<KPiece>,
        val: ClaimVal,
    },
    Kept,
    Unresolved,
    /// Rejected by the table or by `mixed_set` (§5.2).
    Rejected {
        cause: Cause,
        reason: Reason,
        macro_site: Option<MacroSite>,
        sample: Sample,
        pins: Option<PinVal>,
    },
    /// Every claim was dropped (§5.2: a `refuse` all of whose subjects are
    /// unselected).
    Nothing,
}

/// A site's outcome and what the rest of reduce needs of it.
#[derive(Debug)]
pub(crate) struct SiteOut {
    pub outcome: Outcome,
    /// The site's `keep` and `unresolved` claims, if it has any and is not
    /// live, or its `unresolved` claims if it is live: a range that
    /// contests every other live site it shares a byte with (§5.4).
    pub blocking: Option<Sample>,
    /// The least subject of the site's claims that remain.
    pub least_subject: Option<Digest>,
    /// Every `replace` claim that remains a `replace` (a `mixed_set` one
    /// included): the edits of the site, by pieces, with their subjects.
    pub edits: Vec<(Vec<KPiece>, Vec<Digest>)>,
    /// WP-277: the class of the refusal the site was forced past
    /// (`slip_model::force`).
    pub forced: Option<String>,
    /// WP-277 E1: the subjects of a site kept at rung 0 (forced and kept, or
    /// stepped back), for the [`slip_model::force::SUBJECT`] reports a
    /// refutation at rung 0 pins. Empty without E1.
    pub rung0_subjects: Vec<Digest>,
}

/// WP-277 E1: the most subjects a rung-0 site reports.
const RUNG0_SUBJECTS: usize = 8;

/// WP-277 E1: the class a refusal takes rung 0 for, if it is one E1 keeps:
/// a site refusal of a reference site or a `mixed_set` rejection, not a
/// unit's (`unit`: a claim with [`slip_model::force::UNIT_NOTE`], or a
/// reason of [`slip_model::force::unit_refusal`]), which keeps its pins. A
/// site the planner declined starts at rung 0, whatever its reason (design
/// 3.3 c).
fn e1_rung0(cause: Cause, reason: Reason, unit: bool) -> Option<String> {
    if unit || slip_model::force::unit_refusal(reason) {
        return None;
    }
    match cause {
        Cause::SiteRefused => Some(reason.name().to_owned()),
        Cause::MixedSet => Some(cause.name().to_owned()),
        _ => None,
    }
}

/// WP-277 E1: whether one of `vals` is a unit's claim
/// ([`slip_model::force::UNIT_NOTE`]).
fn unit_claim<'a>(mut vals: impl Iterator<Item = &'a ClaimVal>) -> bool {
    vals.any(|v| v.notes.iter().any(|n| n.as_slice() == slip_model::force::UNIT_NOTE))
}

/// WP-277 (`slip_model::force`): refusals a site with no candidate of its
/// own is forced past by keeping its bytes as written. Each is one whose
/// kept bytes the post-image judge decides: the name either still finds
/// what it found, or a reader of it fails to parse or verifies `changed`
/// (6): a name no text spells (`macro_body`, `pasted`, `crossing`,
/// `rebuilt`, `unnamed_view`), a declaring `class T` no qualified form
/// keeps declaring (`tag_declares`), uses that need different text
/// (`uses_disagree`), a found set no one spelling keeps (`found_split`), a
/// name trusted through a declined using-declaration (`shadow_declined`),
/// and a directive whose visibility is unknown. Not `linkage_identity`
/// (the provider it breaks against is outside every image the run builds)
/// nor `stay_not_honoured` (one opening cannot both move and keep a block).
fn kept_by_force(reason: Reason) -> bool {
    matches!(
        reason,
        Reason::MacroBody
            | Reason::DirectiveVisibilityUnknown
            | Reason::Rebuilt
            | Reason::Crossing
            | Reason::Pasted
            | Reason::TagDeclares
            | Reason::UnnamedView
            | Reason::UsesDisagree
            | Reason::FoundSplit
            | Reason::ShadowDeclined
    )
}

/// The observers of a set of claims of one site, each counted once: those
/// that made one of them alone, and those whose several claims at the site
/// include one of them (landed WP-062 §4).
fn exact(
    claims: &[(Digest, Stance, ClaimVal)],
    observed: &[(Vec<Digest>, Sample)],
    class: &BTreeSet<Digest>,
) -> Sample {
    let mut out = Sample::default();
    for (v, _, val) in claims {
        if class.contains(v) {
            out.join(&val.single);
        }
    }
    for (variants, s) in observed {
        if variants.iter().any(|v| class.contains(v)) {
            out.join(s);
        }
    }
    out
}

/// The pin set of a `contested` rejection of the one `replace` (or `insert`)
/// `val` (WP-193 FR4, OPEN-1; `spec/migrate.md` §8.3): its subjects, every one
/// selected (a claim some of whose subjects are not is `mixed_set` or a keep),
/// when every shard that made it carries a pin vocabulary. Staying them takes
/// them out of the next round's claims, so the site no longer contests. Empty
/// (`pin none`) when the claim has no subject; absent without a vocabulary, so
/// the edit sets of every other transform keep their bytes.
fn contested_pins(val: &ClaimVal) -> Option<PinVal> {
    val.vocab.then(|| (val.subjects.clone(), Vec::new()))
}

/// The table, with §5.2's treatment first. When several rows reject, the
/// cause is the first of `mixed_set`, `site_refused`, `divergent`,
/// `contested` (landed WP-062 §4). `observed`: the site's
/// [`Entry::Observed`](crate::records::Entry::Observed) records.
#[allow(clippy::too_many_lines)]
pub(crate) fn site(
    at: &Site,
    claims: Vec<(Stance, Vec<KPiece>, ClaimVal)>,
    observed: &[(Vec<Digest>, Sample)],
    selected: &BTreeSet<Digest>,
) -> SiteOut {
    let claims: Vec<(Digest, Stance, Vec<KPiece>, ClaimVal)> =
        claims.into_iter().map(|(st, p, v)| (variant(at, st, &p), st, p, v)).collect();
    let mut keep: BTreeSet<Digest> = BTreeSet::new();
    let mut unresolved: BTreeSet<Digest> = BTreeSet::new();
    let mut refuse: Option<ClaimVal> = None;
    let mut refuse_class: BTreeSet<Digest> = BTreeSet::new();
    let mut replaces: Vec<(Vec<KPiece>, ClaimVal)> = Vec::new();
    let mut replace_class: BTreeSet<Digest> = BTreeSet::new();
    let mut mixed: Vec<ClaimVal> = Vec::new();
    let mut mixed_class: BTreeSet<Digest> = BTreeSet::new();
    let mut subjects: Vec<Digest> = Vec::new();
    let mut edits = Vec::new();
    let mut vals: Vec<(Digest, Stance, ClaimVal)> = Vec::with_capacity(claims.len());
    for (v, stance, pieces, val) in claims {
        let n = val.subjects.len();
        let s = val.subjects.iter().filter(|k| selected.contains(k)).count();
        let none_selected = n > 0 && s == 0;
        let some_not = n > 0 && s > 0 && s < n;
        match stance {
            Stance::Replace if none_selected => {
                keep.insert(v);
            }
            Stance::Replace if some_not => {
                edits.push((pieces, val.subjects.clone()));
                mixed.push(val.clone());
                mixed_class.insert(v);
            }
            Stance::Replace => {
                edits.push((pieces.clone(), val.subjects.clone()));
                replaces.push((pieces, val.clone()));
                replace_class.insert(v);
            }
            Stance::Refuse if none_selected => continue,
            Stance::Refuse if some_not => {
                mixed.push(val.clone());
                mixed_class.insert(v);
            }
            Stance::Refuse => {
                refuse_class.insert(v);
                match &mut refuse {
                    Some(r) => r.join(&val),
                    None => refuse = Some(val.clone()),
                }
            }
            Stance::Keep => {
                keep.insert(v);
            }
            Stance::Unresolved => {
                unresolved.insert(v);
            }
        }
        subjects = union(&subjects, &val.subjects);
        vals.push((v, stance, val));
    }
    // WP-277 E1: a unit's refusal (the block planner's) keeps its pins.
    let e1_unit = unit_claim(refuse.iter().chain(&mixed));
    let least_subject = subjects.first().copied();
    let count = |class: &BTreeSet<Digest>| exact(&vals, observed, class);

    let step =
        if at.lo < at.hi { slip_model::force::rung(&at.path, at.lo, at.hi) } else { Rung::Refuse };
    let forcing = step < Rung::Refuse;
    let mut outcome = if !mixed.is_empty() {
        let mut m = None;
        for v in &mixed {
            m = least_macro(m, v.macro_site.clone());
        }
        Outcome::Rejected {
            cause: Cause::MixedSet,
            reason: Reason::None,
            macro_site: m,
            sample: count(&mixed_class),
            pins: None,
        }
    } else if let Some(r) = refuse {
        Outcome::Rejected {
            cause: Cause::SiteRefused,
            reason: r.reason,
            macro_site: r.macro_site,
            sample: count(&refuse_class),
            pins: r.pins,
        }
    } else if replaces.len() >= 2 {
        let mut m = None;
        for (_, v) in &replaces {
            m = least_macro(m, v.macro_site.clone());
        }
        Outcome::Rejected {
            cause: Cause::Divergent,
            reason: Reason::None,
            macro_site: m,
            sample: count(&replace_class),
            pins: None,
        }
    } else if let Some((pieces, val)) = replaces.last().cloned() {
        if keep.is_empty() {
            Outcome::Live { pieces, val }
        } else {
            let pins = contested_pins(&val);
            Outcome::Rejected {
                cause: Cause::Contested,
                reason: Reason::None,
                macro_site: val.macro_site,
                sample: count(&keep),
                pins,
            }
        }
    } else if !keep.is_empty() {
        Outcome::Kept
    } else if !unresolved.is_empty() {
        Outcome::Unresolved
    } else {
        Outcome::Nothing
    };

    // WP-277: a refused, divergent or contested site with a candidate
    // writes it (the first by claim order); one with none keeps its bytes
    // when its refusal is of a class forcing keeps. Neither pins. On the
    // undo ladder's first step ([`Rung::Keep`]) the site keeps its bytes,
    // pinning nothing. (6): a contested site (some observers keep its bytes,
    // one writes them) is one whose candidate's image the judge decides.
    let mut forced = None;
    let e1 = slip_model::force::e1();
    // WP-277 E1: a reference site the planner declined (refused, or a
    // `mixed_set`) takes rung 0 on any rung above its own refusal: its bytes
    // as written, no candidate, no pin.
    if forcing
        && e1
        && let Outcome::Rejected { cause, reason, .. } = &outcome
        && let Some(class) = e1_rung0(*cause, *reason, e1_unit)
    {
        edits.clear();
        keep.extend(refuse_class.iter().chain(&mixed_class));
        outcome = Outcome::Kept;
        forced = Some(class);
    }
    // WP-277 E1: a unit's refusal keeps its pins: the physical closure.
    if forcing
        && !(e1 && e1_unit)
        && let Outcome::Rejected { cause, reason, .. } = &outcome
    {
        let (cause, reason) = (*cause, *reason);
        let class = match cause {
            Cause::Divergent | Cause::Contested => Some(cause.name().to_owned()),
            Cause::SiteRefused if !replaces.is_empty() || kept_by_force(reason) => {
                Some(reason.name().to_owned())
            }
            _ => None,
        };
        if let Some(class) = class {
            outcome = if let Some((pieces, val)) =
                replaces.first().cloned().filter(|_| step == Rung::Forced)
            {
                edits.retain(|(p, _)| *p == pieces);
                Outcome::Live { pieces, val }
            } else {
                edits.clear();
                keep.append(&mut refuse_class);
                Outcome::Kept
            };
            forced = Some(class);
        }
    }
    // WP-277 (5): a stepped-back site ([`Rung::Back`]) keeps its bytes
    // whatever its claims, and every observer that claimed it keeps them.
    if step == Rung::Back && matches!(outcome, Outcome::Live { .. } | Outcome::Rejected { .. }) {
        // WP-277 E1: a stepped-back site is at rung 0, named by its refusal's
        // class, or `refuted` for a written edit the judge refuted.
        if e1 && forced.is_none() {
            forced = Some(match &outcome {
                Outcome::Rejected { cause: Cause::SiteRefused, reason, .. } => {
                    reason.name().to_owned()
                }
                Outcome::Rejected { cause, .. } => cause.name().to_owned(),
                _ => E1_REFUTED.to_owned(),
            });
        }
        edits.clear();
        keep.extend(replace_class.iter().chain(&refuse_class).chain(&mixed_class));
        outcome = Outcome::Kept;
    }
    let rung0_subjects = if e1 && forced.is_some() && matches!(outcome, Outcome::Kept) {
        subjects.iter().take(RUNG0_SUBJECTS).copied().collect()
    } else {
        Vec::new()
    };

    let blocking = if let Outcome::Live { .. } = outcome {
        (!unresolved.is_empty()).then(|| count(&unresolved))
    } else {
        let both: BTreeSet<Digest> = keep.union(&unresolved).copied().collect();
        (!both.is_empty()).then(|| count(&both))
    };
    SiteOut { outcome, blocking, least_subject, edits, forced, rung0_subjects }
}

/// What §5.4's table makes of an insertion site (WP-174).
#[derive(Debug)]
pub(crate) enum InsertOutcome {
    Live {
        token: TokenRange,
        pieces: Vec<KPiece>,
        val: ClaimVal,
    },
    Kept,
    Unresolved,
    Rejected {
        cause: Cause,
        reason: Reason,
        macro_site: Option<MacroSite>,
        sample: Sample,
        pins: Option<PinVal>,
    },
    Nothing,
}

/// An insertion site's outcome and what the rest of reduce needs of it.
#[derive(Debug)]
pub(crate) struct InsertSiteOut {
    pub outcome: InsertOutcome,
    pub least_subject: Option<Digest>,
    /// Every `insert` claim that remains an `insert` (a `mixed_set` one
    /// included): `(token, pieces, subjects)`.
    pub edits: Vec<(TokenRange, Vec<KPiece>, Vec<Digest>)>,
    /// WP-277: as [`SiteOut::forced`].
    pub forced: Option<String>,
    /// WP-277 E1: as [`SiteOut::rung0_subjects`].
    pub rung0_subjects: Vec<Digest>,
}

/// WP-277 E1: the class of a stepped-back site whose written edit the judge
/// refuted (no refusal of its own).
pub(crate) const E1_REFUTED: &str = "refuted";

/// §5.2's treatment and §5.4's table for an insertion site `(file, at, side,
/// rank)`. Identical precedence to [`site`]: `mixed_set`, `site_refused`,
/// `divergent`, `contested`.
#[allow(clippy::too_many_lines)]
pub(crate) fn insert_site(
    at: &ISite,
    claims: Vec<(InsertStance, Option<TokenRange>, Vec<KPiece>, ClaimVal)>,
    observed: &[(Vec<Digest>, Sample)],
    selected: &BTreeSet<Digest>,
) -> InsertSiteOut {
    let claims: Vec<_> = claims
        .into_iter()
        .map(|(st, tok, p, v)| (insert_variant(at, st, tok, &p), st, tok, p, v))
        .collect();
    let mut keep: BTreeSet<Digest> = BTreeSet::new();
    let mut unresolved: BTreeSet<Digest> = BTreeSet::new();
    let mut refuse: Option<ClaimVal> = None;
    let mut refuse_class: BTreeSet<Digest> = BTreeSet::new();
    let mut inserts: Vec<(TokenRange, Vec<KPiece>, ClaimVal)> = Vec::new();
    let mut insert_class: BTreeSet<Digest> = BTreeSet::new();
    let mut mixed: Vec<ClaimVal> = Vec::new();
    let mut mixed_class: BTreeSet<Digest> = BTreeSet::new();
    let mut subjects: Vec<Digest> = Vec::new();
    let mut edits = Vec::new();
    let mut vals: Vec<(Digest, Stance, ClaimVal)> = Vec::with_capacity(claims.len());
    for (v, stance, token, pieces, val) in claims {
        let n = val.subjects.len();
        let s = val.subjects.iter().filter(|k| selected.contains(k)).count();
        let none_selected = n > 0 && s == 0;
        let some_not = n > 0 && s > 0 && s < n;
        match stance {
            InsertStance::Insert if none_selected => {
                keep.insert(v);
            }
            InsertStance::Insert if some_not => {
                let tok = token.expect("validated insert claim has a bound token");
                edits.push((tok, pieces, val.subjects.clone()));
                mixed.push(val.clone());
                mixed_class.insert(v);
            }
            InsertStance::Insert => {
                let tok = token.expect("validated insert claim has a bound token");
                edits.push((tok, pieces.clone(), val.subjects.clone()));
                inserts.push((tok, pieces, val.clone()));
                insert_class.insert(v);
            }
            InsertStance::Refuse if none_selected => continue,
            InsertStance::Refuse if some_not => {
                mixed.push(val.clone());
                mixed_class.insert(v);
            }
            InsertStance::Refuse => {
                refuse_class.insert(v);
                match &mut refuse {
                    Some(r) => r.join(&val),
                    None => refuse = Some(val.clone()),
                }
            }
            InsertStance::Keep => {
                keep.insert(v);
            }
            InsertStance::Unresolved => {
                unresolved.insert(v);
            }
        }
        subjects = union(&subjects, &val.subjects);
        vals.push((v, Stance::Replace, val));
    }
    // WP-277 E1: a unit's refusal (the block planner's) keeps its pins.
    let e1_unit = unit_claim(refuse.iter().chain(&mixed));
    let least_subject = subjects.first().copied();
    let count = |class: &BTreeSet<Digest>| exact(&vals, observed, class);

    let step = slip_model::force::rung(&at.path, at.at, at.at);
    let forcing = step < Rung::Refuse;
    let mut outcome = if !mixed.is_empty() {
        let mut m = None;
        for v in &mixed {
            m = least_macro(m, v.macro_site.clone());
        }
        InsertOutcome::Rejected {
            cause: Cause::MixedSet,
            reason: Reason::None,
            macro_site: m,
            sample: count(&mixed_class),
            pins: None,
        }
    } else if let Some(r) = refuse {
        InsertOutcome::Rejected {
            cause: Cause::SiteRefused,
            reason: r.reason,
            macro_site: r.macro_site,
            sample: count(&refuse_class),
            pins: r.pins,
        }
    } else if inserts.len() >= 2 {
        let mut m = None;
        for (_, _, v) in &inserts {
            m = least_macro(m, v.macro_site.clone());
        }
        InsertOutcome::Rejected {
            cause: Cause::Divergent,
            reason: Reason::None,
            macro_site: m,
            sample: count(&insert_class),
            pins: None,
        }
    } else if let Some((token, pieces, val)) = inserts.last().cloned() {
        if keep.is_empty() {
            InsertOutcome::Live { token, pieces, val }
        } else {
            let pins = contested_pins(&val);
            InsertOutcome::Rejected {
                cause: Cause::Contested,
                reason: Reason::None,
                macro_site: val.macro_site,
                sample: count(&keep),
                pins,
            }
        }
    } else if !keep.is_empty() {
        InsertOutcome::Kept
    } else if !unresolved.is_empty() {
        InsertOutcome::Unresolved
    } else {
        InsertOutcome::Nothing
    };

    // WP-277: as in [`site`].
    let mut forced = None;
    let e1 = slip_model::force::e1();
    if forcing
        && e1
        && let InsertOutcome::Rejected { cause, reason, .. } = &outcome
        && let Some(class) = e1_rung0(*cause, *reason, e1_unit)
    {
        edits.clear();
        outcome = InsertOutcome::Kept;
        forced = Some(class);
    }
    if forcing
        && !(e1 && e1_unit)
        && let InsertOutcome::Rejected { cause, reason, .. } = &outcome
    {
        let (cause, reason) = (*cause, *reason);
        let class = match cause {
            Cause::Divergent | Cause::Contested => Some(cause.name().to_owned()),
            Cause::SiteRefused if !inserts.is_empty() || kept_by_force(reason) => {
                Some(reason.name().to_owned())
            }
            _ => None,
        };
        if let Some(class) = class {
            outcome = if let Some((token, pieces, val)) =
                inserts.first().cloned().filter(|_| step == Rung::Forced)
            {
                edits.retain(|(t, p, _)| (*t, p) == (token, &pieces));
                InsertOutcome::Live { token, pieces, val }
            } else {
                edits.clear();
                InsertOutcome::Kept
            };
            forced = Some(class);
        }
    }
    // WP-277 (5): as in [`site`].
    if step == Rung::Back
        && matches!(outcome, InsertOutcome::Live { .. } | InsertOutcome::Rejected { .. })
    {
        if e1 && forced.is_none() {
            forced = Some(match &outcome {
                InsertOutcome::Rejected { cause: Cause::SiteRefused, reason, .. } => {
                    reason.name().to_owned()
                }
                InsertOutcome::Rejected { cause, .. } => cause.name().to_owned(),
                _ => E1_REFUTED.to_owned(),
            });
        }
        edits.clear();
        outcome = InsertOutcome::Kept;
    }
    let rung0_subjects = if e1 && forced.is_some() && matches!(outcome, InsertOutcome::Kept) {
        subjects.iter().take(RUNG0_SUBJECTS).copied().collect()
    } else {
        Vec::new()
    };

    InsertSiteOut { outcome, least_subject, edits, forced, rung0_subjects }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-277 E1 (c): a reference site's refusal (any reason but a unit's)
    /// and a `mixed_set` rejection take rung 0, by their class; a unit's
    /// refusal (the block planner's claim, or a unit reason) and the other
    /// causes do not.
    #[test]
    fn wp277_e1_rung_0_takes_reference_refusals_not_a_units() {
        let refused = |reason, unit| e1_rung0(Cause::SiteRefused, reason, unit);
        assert_eq!(refused(Reason::Crossing, false).as_deref(), Some("crossing"));
        assert_eq!(
            refused(Reason::DirectiveVisibilityUnknown, false).as_deref(),
            Some("directive_visibility_unknown")
        );
        assert_eq!(refused(Reason::MacroBody, true), None);
        assert_eq!(refused(Reason::StayNotHonoured, false), None);
        assert_eq!(refused(Reason::LinkageIdentity, false), None);
        assert_eq!(e1_rung0(Cause::MixedSet, Reason::None, false).as_deref(), Some("mixed_set"));
        assert_eq!(e1_rung0(Cause::Contested, Reason::None, false), None);
        assert_eq!(e1_rung0(Cause::Divergent, Reason::None, false), None);
    }

    /// WP-277 (6): the classes forcing keeps as written are the ones whose
    /// kept bytes the judge decides; `linkage_identity` and
    /// `stay_not_honoured` are not among them.
    #[test]
    fn wp277_the_classes_forcing_keeps_are_the_judge_decidable_ones() {
        let kept = [
            Reason::MacroBody,
            Reason::DirectiveVisibilityUnknown,
            Reason::Rebuilt,
            Reason::Crossing,
            Reason::Pasted,
            Reason::TagDeclares,
            Reason::UnnamedView,
            Reason::UsesDisagree,
            Reason::FoundSplit,
            Reason::ShadowDeclined,
        ];
        for reason in kept {
            assert!(kept_by_force(reason), "{}", reason.name());
        }
        for reason in [Reason::LinkageIdentity, Reason::StayNotHonoured, Reason::SpellRejected] {
            assert!(!kept_by_force(reason), "{}", reason.name());
        }
    }
}
