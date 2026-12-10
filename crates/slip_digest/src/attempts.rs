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
//! - a place is a substitution or a specialisation's own entry (no
//!   construct of its own);
//! - a place's row records no selected function: a type row, a template
//!   or name-specifier row, an on-demand token-less row, a row that
//!   names nothing or names what is not a function. Such a row's entity
//!   is an equal tag in G-pat's `sel` and at operand site 9 whatever
//!   was selected, so its equality is no proof;
//! - a place's holder has no unit the walk wrote.

use std::collections::HashMap;

use slip_kiln::kiln::ast::written_refs::{
    RefRole, SelectionPlace, SubstKind, SubstOutcome, TokenLessRole,
};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_model::Digest;
use slip_model::relaxed::AttemptFeed;

use crate::units::Written;
use crate::walk::Walk;

/// Why a key's places prove nothing: Kiln's flag (`PLACE_INCOMPLETE`).
pub(crate) const INCOMPLETE: &str = "place/incomplete";
/// Why: Kiln's flag is one of the four `unswept:*` site kinds.
pub(crate) const UNSWEPT: &str = "place/unswept";
/// Why: the key has no place.
pub(crate) const NO_PLACE: &str = "place/none";
/// Why: a place is a substitution or a specialisation's own entry.
pub(crate) const NO_CONSTRUCT: &str = "place/no-construct";
/// Why: a place's row records no selected function.
pub(crate) const NO_SELECTION: &str = "place/no-selection";
/// Why: a place's holder has no unit the walk wrote.
pub(crate) const NO_HOLDER: &str = "place/no-holder-unit";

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
        SelectionPlace::Subst(_) | SelectionPlace::SpecEntry { .. } => Err(NO_CONSTRUCT),
    }
}

/// The feeds of every failed attempt unit in `written`, sorted by
/// `(key, digest)`; see the module documentation.
pub(crate) fn feeds(w: &Walk<'_>, written: &[Written]) -> Vec<AttemptFeed> {
    let ast = w.ast;
    let refs = &ast.written_refs;
    let attempts: Vec<(&Written, _)> = written
        .iter()
        .filter_map(|u| {
            let s = u.part.as_deref()?.substitution.as_ref()?;
            (s.attempt).then_some((u, s.key?))
        })
        .collect();
    if attempts.is_empty() {
        return Vec::new();
    }
    // The units of each entity, substitution units left out.
    let mut by_entity: HashMap<DeclId, Vec<Digest>> = HashMap::new();
    for u in written {
        if u.part.as_deref().is_some_and(|p| p.substitution.is_some()) {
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
    let mut out = Vec::with_capacity(attempts.len());
    for (u, id) in attempts {
        let k = refs.subst_key(id);
        let holders = if !matches!(k.kind, SubstKind::Deduction | SubstKind::PartialMatch)
            || !matches!(k.outcome, SubstOutcome::Failed | SubstOutcome::Rejected)
        {
            Err(NO_PLACE)
        } else if let Some(why) = refs.subst_place_incomplete(id) {
            Err(if why.is_unswept() { UNSWEPT } else { INCOMPLETE })
        } else {
            let places = refs.subst_attempt_places(id);
            if places.is_empty() {
                Err(NO_PLACE)
            } else {
                let mut keys = Vec::new();
                let mut why = None;
                for &p in places {
                    match place(ast, p).and_then(|h| units_of(h).ok_or(NO_HOLDER)) {
                        Ok(units) => keys.extend_from_slice(units),
                        Err(e) => {
                            why = Some(e);
                            break;
                        }
                    }
                }
                if let Some(e) = why {
                    Err(e)
                } else {
                    keys.sort_unstable();
                    keys.dedup();
                    Ok(keys)
                }
            }
        };
        out.push(AttemptFeed { key: u.key, digest: u.digest, holders });
    }
    out.sort_by_key(|a| (a.key, a.digest));
    out
}
