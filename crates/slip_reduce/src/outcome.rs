//! The outcome of one site (`spec/edits.md` §5.4's first table), from its
//! collapsed claims after §5.2's treatment of unselected subjects.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::edits::{InsertStance, MacroSite, Reason, Stance, TokenRange};
use slip_model::editset::Cause;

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
    pub forced_keep: Option<KeptReport>,
    /// The site's `keep` and `unresolved` claims, if it has any and is not
    /// live, or its `unresolved` claims if it is live: a range that
    /// contests every other live site it shares a byte with (§5.4).
    pub blocking: Option<Sample>,
    /// The least subject of the site's claims that remain.
    pub least_subject: Option<Digest>,
    /// Every `replace` claim that remains a `replace` (a `mixed_set` one
    /// included): the edits of the site, by pieces, with their subjects.
    pub edits: Vec<(Vec<KPiece>, Vec<Digest>)>,
}

/// M1 site overrides, selected only for a migration experiment.
#[derive(Clone, Copy, Default)]
pub(crate) struct ForceKeep {
    pub divergent: bool,
    pub rebuilt: bool,
    pub macro_refusals: bool,
}

/// Audit the original outcome at a site converted to Keep.
#[derive(Debug)]
pub(crate) struct KeptReport {
    pub messages: &'static [&'static [u8]],
    pub sample: Sample,
}

impl ForceKeep {
    fn report(
        self,
        cause: Cause,
        reason: Reason,
        pins: Option<&PinVal>,
        sample: &Sample,
    ) -> Option<KeptReport> {
        let messages: &[&[u8]] = match cause {
            Cause::Divergent if self.divergent => &[b"probe m1 f4.divergent"],
            Cause::SiteRefused if self.rebuilt || self.macro_refusals => {
                self.refusal_messages(reason, pins?)
            }
            _ => return None,
        };
        (!messages.is_empty()).then(|| KeptReport { messages, sample: sample.clone() })
    }

    fn refusal_messages(self, reason: Reason, (_, reasons): &PinVal) -> &'static [&'static [u8]] {
        // The displayed reason is the least across observers. Use the full
        // migration pin record so an unrelated refusal still holds the site.
        if reasons.first() != Some(&reason) {
            return &[];
        }
        match reasons.as_slice() {
            [Reason::Rebuilt] if self.rebuilt => &[b"probe m1 f4.rebuilt"],
            [Reason::MacroBody] if self.macro_refusals => &[b"probe m1 f5.macro_body"],
            [Reason::DirectiveVisibilityUnknown] if self.macro_refusals => {
                &[b"probe m1 f5.directive_visibility_unknown"]
            }
            [Reason::MacroBody, Reason::DirectiveVisibilityUnknown] if self.macro_refusals => {
                &[b"probe m1 f5.macro_body", b"probe m1 f5.directive_visibility_unknown"]
            }
            _ => &[],
        }
    }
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
    force: ForceKeep,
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
    let least_subject = subjects.first().copied();
    let count = |class: &BTreeSet<Digest>| exact(&vals, observed, class);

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
    } else if let Some((pieces, val)) = replaces.pop() {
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

    let forced_keep = if let Outcome::Rejected { cause, reason, pins, sample, .. } = &outcome
        && at.lo < at.hi
    {
        force.report(*cause, *reason, pins.as_ref(), sample)
    } else {
        None
    };
    if forced_keep.is_some() {
        outcome = Outcome::Kept;
        // The discarded replacement text and copies never enter geometry.
        // The kept source range protects the original bytes like any Keep.
        edits.clear();
        keep.append(&mut replace_class);
        keep.append(&mut refuse_class);
    }
    let blocking = if let Outcome::Live { .. } = outcome {
        (!unresolved.is_empty()).then(|| count(&unresolved))
    } else {
        let both: BTreeSet<Digest> = keep.union(&unresolved).copied().collect();
        (!both.is_empty()).then(|| count(&both))
    };
    SiteOut { outcome, forced_keep, blocking, least_subject, edits }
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
    pub forced_keep: Option<KeptReport>,
    pub least_subject: Option<Digest>,
    /// Every `insert` claim that remains an `insert` (a `mixed_set` one
    /// included): `(token, pieces, subjects)`.
    pub edits: Vec<(TokenRange, Vec<KPiece>, Vec<Digest>)>,
}

/// §5.2's treatment and §5.4's table for an insertion site `(file, at, side,
/// rank)`. Identical precedence to [`site`]: `mixed_set`, `site_refused`,
/// `divergent`, `contested`.
#[allow(clippy::too_many_lines)]
pub(crate) fn insert_site(
    at: &ISite,
    claims: Vec<(InsertStance, Option<TokenRange>, Vec<KPiece>, ClaimVal)>,
    observed: &[(Vec<Digest>, Sample)],
    selected: &BTreeSet<Digest>,
    force: ForceKeep,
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
    let least_subject = subjects.first().copied();
    let count = |class: &BTreeSet<Digest>| exact(&vals, observed, class);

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
    } else if let Some((token, pieces, val)) = inserts.pop() {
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

    let forced_keep = if let InsertOutcome::Rejected { cause, reason, pins, sample, .. } = &outcome
    {
        // F4 concerns range replacements and their rebuilt sites.
        let macro_only = ForceKeep { macro_refusals: force.macro_refusals, ..ForceKeep::default() };
        macro_only.report(*cause, *reason, pins.as_ref(), sample)
    } else {
        None
    };
    if forced_keep.is_some() {
        outcome = InsertOutcome::Kept;
        edits.clear();
    }
    InsertSiteOut { outcome, forced_keep, least_subject, edits }
}
