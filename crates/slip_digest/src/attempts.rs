//! # What a failed attempt's selection places prove (WP-345)
//!
//! A failed substitution attempt (`subst.rs`, unit flag bit 3) is a
//! candidate Kiln tried and dropped. When an image has it and the other
//! has not, or has it with another digest, the comparison accepts the
//! difference only if the selection it fed is unchanged
//! (`spec/verify.md` §4 step 3). Kiln links each `Deduction` or
//! `PartialMatch` key to the places that tried it (Kiln §18.14.12,
//! WP-4790): the head row of the construct that performed the selection
//! (a call, an operator, a converting constructor, a conversion, a
//! range-for's implicit call). This module says, for each attempt unit
//! the walk wrote, which units hold
//! those constructs: every unit of each holder entity (its own unit, its
//! operand unit, its resolved and `default_argument` units). Those units
//! write what each construct selected, so when they are equal in both
//! images, or accepted as a relaxed pair (§4 step 2r), the selection is.
//!
//! Nothing here reads C++: the places, their holders and what each row
//! selected are Kiln's. A key whose places prove nothing gives a named
//! reason, and the comparison keeps the difference:
//!
//! - Kiln flags the key `PLACE_INCOMPLETE` (any reason: an `unswept:*`
//!   site, a key no place records the selection of, an exemption): its
//!   links are not evidence;
//! - the key has no place;
//! - a place is a specialisation's own entry (no construct of its own);
//! - a place's row records no selected function: a type row, a template
//!   or name-specifier row, an on-demand token-less row, a row that
//!   names nothing or names what is not a function. Such a row's entity
//!   is an equal tag in G-pat's `sel` and at operand site 9 whatever
//!   was selected, so its equality is no proof;
//! - a place's holder has no unit the walk wrote.
//!
//! An attempt made inside another substitution (an alias's bindings, a
//! partial specialisation's match, a nested deduction) is linked to the
//! key of that substitution (`SelectionPlace::Subst`, Kiln's
//! `subst:<outer key>`; WP-391). Such a place gives the outer key's unit
//! (`AttemptFeed::outers`), and the comparison proves the attempt when
//! that unit is the same in both images, or is itself proven: a failed
//! attempt, or a substitution lost on one side (an alias that succeeded
//! inside a lost deduction), whose own places prove, up the chain Kiln
//! records. So each outer key's unit gets a feed too, whatever its
//! outcome. Nothing here works out which attempt made which: the link is
//! Kiln's. It proves nothing when:
//!
//! - the outer key has no unit the walk wrote (a broken chain);
//! - the key is not a `Deduction` or `PartialMatch` and a place is not a
//!   substitution: such a place names where the key was substituted, not
//!   a selection (Kiln §18.14.12, WP-4981).
//!
//! A genuinely one-sided key may carry Kiln's discarded-only mark
//! (§18.14.14, WP-424). Step 3 checks the selections of every named root,
//! including a positively recorded built-in operator. These holders are
//! independent of the attempt's own places: a mark also covers a key used
//! inside a discarded trial.

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::written_refs::{
    REF_BUILTIN, RefRole, SPEC_BUILTIN, SelectionPlace, SubstKeyId, SubstKind, SubstOutcome,
    TokenLessRole,
};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::relaxed::{AttemptFeed, DiscardedProof};

use crate::units::Written;
use crate::walk::Walk;

/// Why a key's places prove nothing: Kiln's flag (`PLACE_INCOMPLETE`).
pub(crate) const INCOMPLETE: &str = "place/incomplete";
/// Why: Kiln's flag is one of the four `unswept:*` site kinds.
pub(crate) const UNSWEPT: &str = "place/unswept";
/// Why: the key has no place.
pub(crate) const NO_PLACE: &str = "place/none";
/// Why: a place is a specialisation's own entry.
pub(crate) const NO_CONSTRUCT: &str = "place/no-construct";
/// Why: a place's row records no selected function.
pub(crate) const NO_SELECTION: &str = "place/no-selection";
/// Why: a place's holder has no unit the walk wrote.
pub(crate) const NO_HOLDER: &str = "place/no-holder-unit";
/// Why: a place is a substitution whose key has no unit the walk wrote.
pub(crate) const NO_OUTER: &str = "place/no-outer-unit";
/// Why: the key is not a selection attempt and a place is not a
/// substitution.
pub(crate) const NOT_SELECTION: &str = "place/not-selection";

/// One place, as [`place`] reads it: the holder whose units write the
/// construct, or why it proves nothing.
type Place = Result<DeclId, &'static str>;

/// Whether a written row of role `role` that selected `entity` is the head
/// row of a construct that records its selected function: a call's or a
/// member access's name, or an operator, naming a function.
pub(crate) fn written_row_proves(ast: &Ast, role: RefRole, entity: Option<DeclId>) -> bool {
    matches!(role, RefRole::Expr | RefRole::Member | RefRole::Operator) && is_function(ast, entity)
}

/// Whether a token-less row of role `role` that selected `entity` records
/// its selected function: a converting constructor, a conversion
/// function, or one of a range-for's implicit calls (`begin`, `end`,
/// `!=`, `++`, `*`; the walk writes each as the expression or the
/// declaration it is, `stmt.rs`). On-demand rows (an initialisation, a
/// return, a throw, a new-expression's initialiser, a type query) do not,
/// nor do the roles this module has no test of.
pub(crate) fn token_less_row_proves(
    ast: &Ast,
    role: TokenLessRole,
    entity: Option<DeclId>,
) -> bool {
    matches!(
        role,
        TokenLessRole::ConvertingCtor
            | TokenLessRole::ConversionFunction
            | TokenLessRole::RangeBegin
            | TokenLessRole::RangeEnd
            | TokenLessRole::RangeNe
            | TokenLessRole::RangeInc
            | TokenLessRole::RangeDeref
    ) && is_function(ast, entity)
}

fn is_function(ast: &Ast, entity: Option<DeclId>) -> bool {
    entity.is_some_and(|d| ast.decls.get(d).kind().is_function())
}

/// The holder of `p`, or why it proves nothing.
fn place(ast: &Ast, p: SelectionPlace) -> Place {
    let refs = &ast.written_refs;
    match p {
        SelectionPlace::Written(id) => {
            let r = refs.get(id);
            if !written_row_proves(ast, r.role, r.entity) {
                return Err(NO_SELECTION);
            }
            r.enclosing.ok_or(NO_HOLDER)
        }
        SelectionPlace::Spec(id) => {
            let s = refs.spec(id);
            if !written_row_proves(ast, refs.get(s.entry).role, s.entity) {
                return Err(NO_SELECTION);
            }
            Ok(s.spec)
        }
        SelectionPlace::TokenLess(id) => {
            let t = refs.token_less(id);
            if !token_less_row_proves(ast, t.role, t.entity) {
                return Err(NO_SELECTION);
            }
            t.spec.or(t.holder).ok_or(NO_HOLDER)
        }
        // An outer substitution is no construct either: `proof` reads its key.
        SelectionPlace::SpecEntry { .. } | SelectionPlace::Subst(_) => Err(NO_CONSTRUCT),
    }
}

/// A discarded root can positively name a built-in operator. The holder
/// writes its opcode and converted operands (and, for a specialization
/// row, the explicit built-in selection).
fn discarded_place(ast: &Ast, p: SelectionPlace) -> Place {
    let refs = &ast.written_refs;
    match p {
        SelectionPlace::Written(id) => {
            let r = refs.get(id);
            if r.role == RefRole::Operator && r.flags & REF_BUILTIN != 0 && r.entity.is_none() {
                return r.enclosing.ok_or(NO_HOLDER);
            }
        }
        SelectionPlace::Spec(id) => {
            let s = refs.spec(id);
            if refs.get(s.entry).role == RefRole::Operator
                && s.flags & SPEC_BUILTIN != 0
                && s.entity.is_none()
            {
                return Ok(s.spec);
            }
        }
        _ => {}
    }
    place(ast, p)
}

/// The feeds of every failed attempt unit in `written`, and of every
/// substitution unit an attempt was made in, up the chain (WP-391), sorted
/// by `(key, digest)`; see the module documentation.
pub(crate) fn feeds(w: &Walk<'_>, written: &[Written]) -> Vec<AttemptFeed> {
    let ast = w.ast;
    let attempts: Vec<(&Written, SubstKeyId)> = written
        .iter()
        .filter_map(|u| {
            let s = u.part.as_deref()?.substitution.as_ref()?;
            (s.attempt).then_some((u, s.key?))
        })
        .collect();
    if attempts.is_empty() {
        return Vec::new();
    }
    // The units of each entity, substitution units left out; the unit of
    // each Kiln key.
    let mut by_entity: HashMap<DeclId, Vec<Digest>> = HashMap::new();
    let mut by_subst: HashMap<SubstKeyId, &Written> = HashMap::new();
    for u in written {
        if let Some(s) = u.part.as_deref().and_then(|p| p.substitution.as_ref()) {
            if let Some(id) = s.key {
                by_subst.insert(id, u);
            }
            continue;
        }
        if let Some(e) = u.entity {
            by_entity.entry(e).or_default().push(u.key);
        }
    }
    // A template's pattern (a function template's function, where a
    // non-dependent call in its body is placed) has its units under the
    // template.
    let units_of = |h: DeclId| -> Option<&Vec<Digest>> {
        let decls = |d: DeclId| std::iter::once(d).chain(ast.redecls_of(d));
        decls(h)
            .chain(ast.described_template(h).into_iter().flat_map(decls))
            .find_map(|d| by_entity.get(&d))
    };
    let mut discarded = discarded_proofs(ast, written, &attempts, &units_of);
    let mut out = Vec::with_capacity(attempts.len());
    let mut seen: HashSet<SubstKeyId> = attempts.iter().map(|&(_, id)| id).collect();
    // The attempts, then each outer key's unit not yet given a feed.
    let mut todo: Vec<(&Written, SubstKeyId, bool)> =
        attempts.into_iter().map(|(u, id)| (u, id, true)).collect();
    while let Some((u, id, attempt)) = todo.pop() {
        let (holders, outers) = match proof(ast, id, attempt, &units_of, &by_subst) {
            Ok((mut holders, outers)) => {
                holders.sort_unstable();
                holders.dedup();
                let mut keys: Vec<Digest> = Vec::with_capacity(outers.len());
                for o in outers {
                    let ou = by_subst[&o];
                    keys.push(ou.key);
                    if seen.insert(o) {
                        todo.push((ou, o, false));
                    }
                }
                keys.sort_unstable();
                keys.dedup();
                (Ok(holders), keys)
            }
            Err(why) => (Err(why), Vec::new()),
        };
        let discarded = discarded.remove(&u.key);
        out.push(AttemptFeed { key: u.key, digest: u.digest, holders, outers, discarded });
    }
    out.sort_by_key(|a| (a.key, a.digest));
    out
}

/// Every raw occurrence of a key must prove every root. Count the units
/// as grouping will, so comparison can check that its open groups hold
/// all the occurrences in this image.
fn discarded_proofs<'u>(
    ast: &Ast,
    written: &[Written],
    attempts: &[(&Written, SubstKeyId)],
    units_of: &dyn Fn(DeclId) -> Option<&'u Vec<Digest>>,
) -> HashMap<Digest, DiscardedProof> {
    let refs = &ast.written_refs;
    let keys: HashSet<Digest> = attempts
        .iter()
        .filter(|&&(u, id)| u.cause().is_none() && !refs.subst_discard_marks(id).is_empty())
        .map(|(u, _)| u.key)
        .collect();
    if keys.is_empty() {
        return HashMap::new();
    }
    #[derive(Default)]
    struct Pending<'a> {
        units: HashSet<(GroupClass, &'a [u8], Digest)>,
        holders: Vec<Digest>,
    }
    let mut pending = HashMap::new();
    for u in written.iter().filter(|u| keys.contains(&u.key)) {
        let proof = pending.entry(u.key).or_insert_with(|| Some(Pending::default()));
        let Some(proving) = proof.as_mut() else { continue };
        if u.cause().is_some() {
            *proof = None;
            continue;
        }
        let Some(id) = u.substitution().and_then(|s| s.key) else {
            *proof = None;
            continue;
        };
        let roots = refs.subst_discard_marks(id);
        if roots.is_empty() || refs.subst_discard_more(id) != 0 {
            *proof = None;
            continue;
        }
        proving.units.insert((u.class, u.file.as_ref(), u.digest));
        for &(_, root) in roots {
            let place = discarded_place(ast, refs.discard_trial(root).place);
            let Some(units) = place.ok().and_then(units_of) else {
                *proof = None;
                break;
            };
            proving.holders.extend_from_slice(units);
        }
    }
    pending
        .into_iter()
        .filter_map(|(key, proving)| {
            let Pending { units, mut holders } = proving?;
            holders.sort_unstable();
            holders.dedup();
            Some((key, DiscardedProof { units: units.len(), holders }))
        })
        .collect()
}

/// What the places of key `id` give (the units of their holders; the outers as Kiln's
/// keys, each with a unit the walk wrote): every place must prove. A key
/// given as an `attempt` must have failed; an outer key need not, since
/// what it fed is what the attempt made in it fed.
fn proof<'u>(
    ast: &Ast,
    id: SubstKeyId,
    attempt: bool,
    units_of: &dyn Fn(DeclId) -> Option<&'u Vec<Digest>>,
    by_subst: &HashMap<SubstKeyId, &Written>,
) -> Result<(Vec<Digest>, Vec<SubstKeyId>), &'static str> {
    let refs = &ast.written_refs;
    let k = refs.subst_key(id);
    if attempt && !matches!(k.outcome, SubstOutcome::Failed | SubstOutcome::Rejected) {
        return Err(NO_PLACE);
    }
    if let Some(why) = refs.subst_place_incomplete(id) {
        return Err(if why.is_unswept() { UNSWEPT } else { INCOMPLETE });
    }
    let places = refs.subst_attempt_places(id);
    if places.is_empty() {
        return Err(NO_PLACE);
    }
    let selection = matches!(k.kind, SubstKind::Deduction | SubstKind::PartialMatch);
    let (mut holders, mut outers) = (Vec::new(), Vec::new());
    for &p in places {
        match p {
            SelectionPlace::Subst(o) if by_subst.contains_key(&o) => outers.push(o),
            SelectionPlace::Subst(_) => return Err(NO_OUTER),
            _ if !selection => return Err(NOT_SELECTION),
            _ => {
                holders
                    .extend_from_slice(place(ast, p).and_then(|h| units_of(h).ok_or(NO_HOLDER))?);
            }
        }
    }
    Ok((holders, outers))
}
