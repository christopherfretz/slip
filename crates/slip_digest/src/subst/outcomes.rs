//! Kiln's outcome selection under Slip's declaration correspondence.
use super::{FastMap, Stream, Walk, Written, attempt, built_root, write_slot};
use slip_kiln::kiln::ast::written_refs::{
    KeyOutcomeMembership, OutcomeFailReason, OutcomeRowRef, PlaceIncomplete, ROUTES_COMPLETE,
    SelectionPlace, SubstKeyOutcomeHandles, SubstKeyOwner,
};
use slip_kiln::kiln::source::Loc;
use slip_model::relaxed::{AttemptFeed, EntryPoint, OutcomeRow, SubstitutionOutcome};

pub(super) fn membership_tag(m: KeyOutcomeMembership) -> u64 {
    match m {
        KeyOutcomeMembership::InOutcome => 1,
        KeyOutcomeMembership::EvidenceOnly => 2,
        KeyOutcomeMembership::Unplaced(reason) => 3 + reason as u64,
        _ => 0,
    }
}

// A produced use can give the key InOutcome membership even when Kiln
// separately marked another place incomplete. Unplaced can also be inherited.
pub(super) fn unplaced(
    membership: KeyOutcomeMembership,
    direct: Option<PlaceIncomplete>,
) -> Option<PlaceIncomplete> {
    match membership {
        KeyOutcomeMembership::Unplaced(reason) => Some(reason),
        KeyOutcomeMembership::InOutcome | KeyOutcomeMembership::EvidenceOnly => direct,
        _ => Some(PlaceIncomplete::Unplaced),
    }
}

fn point(w: &Walk<'_>, loc: Loc) -> Option<EntryPoint> {
    let (file, offset) = w.sm.file_and_offset(w.sm.spelling_loc(loc))?;
    Some((w.cached_file_path(file).to_vec(), u64::from(offset)))
}

fn failure(s: &mut Stream, reason: OutcomeFailReason) {
    match reason {
        OutcomeFailReason::Mismatch => s.uv(1),
        OutcomeFailReason::Constraint => s.uv(2),
        OutcomeFailReason::Child => s.uv(3),
        OutcomeFailReason::Memo => s.uv(4),
        OutcomeFailReason::NoViableCallee => s.uv(5),
        OutcomeFailReason::Diagnostic(name) => s.uv(6).bytes(name.as_bytes()),
        _ => s.indeterminate(super::OUTCOME),
    };
}

fn row(w: &mut Walk<'_>, selected: OutcomeRowRef, incomplete: &mut bool) -> OutcomeRow {
    let refs = &w.ast.written_refs;
    let r = refs.subst_row(selected.row);
    let entry = refs.get(r.entry);
    let mut s = Stream::new();
    s.uv(entry.role as u64).uv(r.how as u64).uv(u64::from(r.flags));
    w.write_ref_opt(&mut s, r.entity.map(|d| w.entity(d)));
    s.opt(r.found.is_some());
    if let Some(d) = r.found {
        w.write_found_ref(&mut s, w.entity(d));
    }
    w.write_ref_opt(&mut s, r.naming_class);
    let route_set = r.routes.filter(|_| selected.routes_in_outcome);
    s.opt(route_set.is_some());
    if let Some(set) = route_set {
        let complete = refs.route_flags_of(set) & ROUTES_COMPLETE != 0;
        s.opt(complete);
        if complete {
            let mut routes = Vec::new();
            for route in
                refs.routes_of(set).iter().filter(|route| refs.subst_route_selected(r, route))
            {
                let mut one = Stream::new();
                attempt::lookup_route(w, &mut one, route);
                s.absorb_stream(&one);
                routes.push(one.as_bytes().to_vec());
            }
            routes.sort_unstable();
            routes.dedup();
            s.count(routes.len());
            for route in routes {
                s.bytes(&route);
            }
        } else {
            *incomplete = true;
        }
    }
    let lo = point(w, entry.range.lo);
    let hi = point(w, entry.range.hi);
    let directive = r.udir.and_then(|d| point(w, w.ast.decls.get(d).loc()));
    *incomplete |= s.cause().is_some() || (r.udir.is_some() && directive.is_none());
    OutcomeRow { lo, hi, directive, payload: s.finish("substitution-row").digest }
}

fn project(w: &mut Walk<'_>, h: &SubstKeyOutcomeHandles) -> SubstitutionOutcome {
    let saved = w.take_unit();
    let mut s = Stream::new();
    s.uv(h.kind as u64).uv(h.outcome as u64);
    w.write_ref(&mut s, w.entity(h.template));
    w.write_args(&mut s, h.converted_args);
    s.opt(h.deduced_args.is_some());
    if let Some(args) = h.deduced_args {
        w.write_args(&mut s, args);
    }
    w.write_ref_opt(&mut s, h.specialization.map(|d| w.entity(d)));
    s.opt(h.fail.is_some());
    if let Some(f) = h.fail {
        failure(&mut s, f.reason);
        s.opt(f.entry.is_some()).opt(f.child.is_some());
        if let Some(child) = f.child {
            attempt::delegation(w, &mut s, child);
        }
    }
    crate::operands::begin_inline(w);
    let root = h.root(&w.ast.written_refs);
    let built = built_root(w, h.key, root);
    let saved_root = std::mem::replace(&mut w.in_root, true);
    s.count(root.len());
    for &slot in root {
        write_slot(w, &mut s, h.kind, slot, built);
    }
    w.in_root = saved_root;
    s.count(h.produced_delegations.len());
    for &edge in &h.produced_delegations {
        attempt::delegation(w, &mut s, edge);
    }
    let mut incomplete = s.cause().is_some();
    let rows = h.rows.iter().map(|&r| row(w, r, &mut incomplete)).collect();
    let failure = h.fail.and_then(|f| f.entry_loc).and_then(|loc| point(w, loc));
    w.restore_unit(saved);
    SubstitutionOutcome { head: s.finish("substitution-outcome").digest, failure, rows, incomplete }
}

pub(crate) fn feeds(w: &mut Walk<'_>, written: &[Written]) -> Vec<AttemptFeed> {
    let ast = w.ast;
    let refs = &ast.written_refs;
    let Some(index) = w.subst_index.take() else { return Vec::new() };
    let keys: FastMap<_, _> = written
        .iter()
        .filter_map(|u| Some((u.part.as_deref()?.substitution.as_ref()?.key?, u)))
        .collect();
    let mut result = Vec::with_capacity(keys.len());
    // The hash table only answers owner queries. Visit in recorded order.
    for u in written {
        let Some(part) = u.substitution() else { continue };
        let Some(id) = part.key else { continue };
        let h = ast.subst_key_outcome_handles(id, w.sm);
        let membership = index.key_membership(id);
        let outcome =
            (!matches!(membership, KeyOutcomeMembership::EvidenceOnly)).then(|| project(w, &h));
        let unplaced = unplaced(membership, refs.subst_place_incomplete(id))
            .map(|reason| format!("{reason:?}"));
        let mut places = Vec::new();
        for &(owner, role) in index.key_owners(id) {
            let loc = match owner {
                SubstKeyOwner::Key(k) | SubstKeyOwner::Place(SelectionPlace::Subst(k)) => {
                    if let Some(parent) = keys.get(&k) {
                        places.push(format!("{role:?} outer {}", parent.key));
                    }
                    continue;
                }
                SubstKeyOwner::Place(p) => match p {
                    SelectionPlace::Written(e) | SelectionPlace::SpecEntry { entry: e, .. } => {
                        refs.get(e).range.lo
                    }
                    SelectionPlace::Spec(e) => refs.get(refs.spec(e).entry).range.lo,
                    SelectionPlace::TokenLess(e) => refs.token_less(e).loc,
                    SelectionPlace::Subst(_) => unreachable!(),
                },
                _ => continue,
            };
            if let Some((file, offset)) = point(w, loc) {
                places
                    .push(format!("{role:?} {}@{offset}", slip_model::text_escape::escape(&file)));
            }
        }

        places.sort();
        result.push(AttemptFeed {
            key: u.key,
            digest: u.digest,
            kind: format!("{:?}", h.kind),
            census: super::outcome_facts(w, part),
            outcome,
            unplaced,
            places,
            failure: h.fail.map(|f| format!("{:?}", f.reason)),
            diagnostic: h.fail.map(|f| f.diag.spelling().to_owned()),
        });
    }
    result.sort_by_key(|f| (f.key, f.digest));
    result
}

#[cfg(test)]
#[path = "projection.rs"]
mod projection;
