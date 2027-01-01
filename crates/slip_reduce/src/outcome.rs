//! The outcome of one site (`spec/edits.md` §5.4's first table), from its
//! collapsed claims after §5.2's treatment of unselected subjects.

use std::collections::BTreeSet;

use slip_model::Digest;
use slip_model::edits::{InsertStance, MacroSite, OFFERED_NOTE, Reason, Stance, TokenRange, tiers};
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
    /// The site's `keep` and `unresolved` claims, if it has any and is not
    /// live, or its `unresolved` claims if it is live: a range that
    /// contests every other live site it shares a byte with (§5.4).
    pub blocking: Option<Sample>,
    /// The least subject of the site's claims that remain.
    pub least_subject: Option<Digest>,
    /// Every `replace` claim that remains a `replace` (a `mixed_set` one
    /// included): the edits of the site, by pieces, with their subjects.
    pub edits: Vec<(Vec<KPiece>, Vec<Digest>)>,
    /// The two `edits` are the two forms of one edit ([`join_forms`]).
    pub joined: bool,
}

/// One edit of two `replace` claims that are one entity's in two forms
/// (`spec/edits.md` §5.3, WP-1101): a reader that meets the entity's
/// declaration at the token writes a literal piece, and one that meets a
/// reference there a spelled piece. `None` unless the claims have the same
/// subjects, at least one, and the same bytes piece by piece, and differ only
/// in that. The joined edit is spelled: the readers that have the reference
/// answer for it.
fn join_forms(
    (a, a_val): &(Vec<KPiece>, ClaimVal),
    (b, b_val): &(Vec<KPiece>, ClaimVal),
) -> Option<(Vec<KPiece>, ClaimVal)> {
    if a_val.subjects.is_empty() || a_val.subjects != b_val.subjects || a.len() != b.len() {
        return None;
    }
    let piece = |(x, y): (&KPiece, &KPiece)| match (x, y) {
        (KPiece::Literal(bytes), spelled @ KPiece::Spelled { text, .. })
        | (spelled @ KPiece::Spelled { text, .. }, KPiece::Literal(bytes))
            if bytes == text =>
        {
            Some(spelled.clone())
        }
        _ => (x == y).then(|| x.clone()),
    };
    let pieces = a.iter().zip(b).map(piece).collect::<Option<Vec<_>>>()?;
    let mut val = a_val.clone();
    val.join(b_val);
    Some((pieces, val))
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
    let least_subject = subjects.first().copied();
    let count = |class: &BTreeSet<Digest>| exact(&vals, observed, class);

    let mut joined = false;
    if mixed.is_empty()
        && refuse.is_none()
        && let [a, b] = replaces.as_slice()
        && let Some((pieces, mut val)) = join_forms(a, b)
    {
        // An observer that claims both forms is one observer.
        val.sample = count(&replace_class);
        replaces = vec![(pieces, val)];
        joined = true;
    }

    let outcome = if !mixed.is_empty() {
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

    let blocking = if let Outcome::Live { .. } = outcome {
        (!unresolved.is_empty()).then(|| count(&unresolved))
    } else {
        let both: BTreeSet<Digest> = keep.union(&unresolved).copied().collect();
        (!both.is_empty()).then(|| count(&both))
    };
    SiteOut { outcome, blocking, least_subject, edits, joined }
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

    let outcome = if !mixed.is_empty() {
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

    InsertSiteOut { outcome, least_subject, edits }
}

// WP-463. The chosen action, independent of agreement. Preserve a map
// record's provenance and the union of the proposal subjects. Keep rows
// remain available for comparison but never block overlapping proposals.
pub(crate) fn chosen_range(
    ladder: Option<&crate::ladder::Ladder>,
    claims: Vec<(Stance, Vec<KPiece>, ClaimVal)>,
) -> Result<SiteOut, String> {
    let mut out = SiteOut {
        outcome: Outcome::Kept,
        blocking: None,
        least_subject: None,
        edits: Vec::new(),
        joined: false,
    };
    let Some(ladder) = ladder else { return Ok(out) };
    let chosen = ladder.chosen();
    let crate::ladder::Rung::Write { pieces, token: None } = chosen else {
        return Ok(out);
    };
    // Sidecar spellings inherit the original record. A refused argument,
    // stringized or offered for its unanswered lookup (WP-885), keeps its
    // T1 provenance and invocation in the overlay.
    let exact = claims.iter().position(|(s, p, _)| *s == Stance::Replace && p == pieces);
    // The record of a reader that expects one of the entities (WP-1055).
    let equal = || {
        claims.iter().position(|(s, p, _)| {
            *s == Stance::Replace && crate::ladder::Rung::replace(p.clone()).is_edit_of(chosen)
        })
    };
    let index = exact
        .or_else(equal)
        .or_else(|| claims.iter().position(|(_, _, v)| v.tiers == tiers::T0))
        .or_else(|| {
            // Equal refusals merge across readers, including one
            // that saw the same range outside an invocation.
            claims.iter().position(|(stance, _, v)| {
                *stance == Stance::Refuse
                    && v.tiers & !tiers::T0 == tiers::T1
                    && v.notes.iter().any(|n| n.starts_with(b"stringized ") || n == OFFERED_NOTE)
            })
        })
        .or_else(|| {
            // A later spelling of a written argument is still that argument.
            claims.iter().position(|(stance, _, v)| {
                *stance == Stance::Replace && v.tiers & !tiers::T0 == tiers::T1
            })
        })
        .ok_or("a ladder spelling has no map record")?;
    let (_, _, mut val) = claims.into_iter().nth(index).ok_or("missing range record")?;
    val.subjects = ladder.subjects.iter().copied().collect();
    val.reason = Reason::None;
    val.pins = None;
    out.least_subject = val.subjects.first().copied();
    out.edits.push((pieces.clone(), val.subjects.clone()));
    out.outcome = Outcome::Live { pieces: pieces.clone(), val };
    Ok(out)
}

pub(crate) fn chosen_insert(
    ladder: Option<&crate::ladder::Ladder>,
    claims: Vec<(InsertStance, Option<TokenRange>, Vec<KPiece>, ClaimVal)>,
) -> Result<InsertSiteOut, String> {
    let mut out =
        InsertSiteOut { outcome: InsertOutcome::Kept, least_subject: None, edits: Vec::new() };
    let Some(ladder) = ladder else { return Ok(out) };
    let chosen = ladder.chosen();
    let crate::ladder::Rung::Write { pieces, token: Some(token) } = chosen else {
        return Ok(out);
    };
    let (_, _, _, mut val) = claims
        .into_iter()
        .find(|(s, t, p, _)| {
            let written = crate::ladder::Rung::Write { pieces: p.clone(), token: *t };
            *s == InsertStance::Insert && written.is_edit_of(chosen)
        })
        .ok_or("an insertion rung has no matching map record")?;
    val.subjects = ladder.subjects.iter().copied().collect();
    out.least_subject = val.subjects.first().copied();
    out.edits.push((*token, pieces.clone(), val.subjects.clone()));
    out.outcome = InsertOutcome::Live { token: *token, pieces: pieces.clone(), val };
    Ok(out)
}
