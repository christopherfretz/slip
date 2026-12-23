//! Failed and rejected substitution evidence (Kiln §18.14.12, WP-318).

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::{DeclName, DeclNameView};
use slip_kiln::kiln::ast::written_refs::{
    QualStep, RefLookup, RegionPart, Route, RouteKind, SubstDelegation, SubstFail, SubstKeyId,
    SubstKind, SubstOutcome, SubstRef, WrittenRefId,
};
use slip_kiln::kiln::ast::{DeclId, QualType};

use crate::Cause;
use crate::stream::Stream;
use crate::walk::{FastMap, Walk};

const FAILURE: Cause = Cause::Unaccounted("substitution/failure");
const ENTRY: Cause = Cause::Unaccounted("substitution/attempt-entry");
pub(super) const DIVERGED: Cause = Cause::Unaccounted("substitution/diverged");

type Entries = FastMap<WrittenRefId, (usize, RegionPart, u16)>;

/// The remaining fields of an attempt, after its ordinary binding rows.
/// The region enumerates the dependent occurrences Kiln accounts for, so
/// the same occurrence has the same ordinal when declarations elsewhere
/// give it a different `WrittenRefId`.
pub(super) fn write(w: &mut Walk<'_>, s: &mut Stream, id: SubstKeyId) {
    let ast = w.ast;
    let refs = &ast.written_refs;
    let entries = refs
        .subst_region(ast, id)
        .enumerate()
        .map(|(i, (entry, part, index))| (entry, (i, part, index)))
        .collect::<Entries>();
    let edges = refs.subst_delegations(id);
    s.section("attempt");
    let failed = refs.subst_key(id).outcome == SubstOutcome::Failed;
    let failure = refs.subst_fail(id);
    if let Some(failure) = failure.filter(|_| failed) {
        s.uv(u64::from(failure.reason.raw()));
        s.opt(failure.entry.is_some());
        if let Some(e) = failure.entry {
            entry(s, &entries, e);
        }
        s.opt(failure.child != SubstFail::NO_CHILD);
        if failure.child != SubstFail::NO_CHILD {
            let child = usize::from(failure.child);
            s.count(child);
            if edges.get(child).and_then(|&edge| refs.subst_delegation_key(edge)).is_none() {
                s.indeterminate(FAILURE);
            }
        }
    } else if failed || failure.is_some() {
        s.uv(0).indeterminate(FAILURE);
    }
    let not_reached = refs.subst_not_reached(id);
    s.count(not_reached.len());
    for &skipped in not_reached {
        entry(s, &entries, skipped);
    }
    // The after-failure list is a suffix of not-reached.
    s.count(refs.subst_after_failure(id).len());
    s.count(edges.len());
    for &edge in edges {
        delegation(w, s, edge);
    }
    let rows = refs.subst_rows(id);
    s.count(rows.len());
    for row in rows {
        entry(s, &entries, row.entry);
        lookup(w, s, row);
    }
}

fn entry(s: &mut Stream, entries: &Entries, id: WrittenRefId) {
    if let Some(&(ordinal, part, index)) = entries.get(&id) {
        s.count(ordinal).uv(part as u64).uv(u64::from(index));
    } else {
        // An entry from another pattern needs that pattern's identity.
        s.indeterminate(ENTRY);
    }
}

fn delegation(w: &mut Walk<'_>, s: &mut Stream, edge: SubstDelegation) {
    let ast = w.ast;
    let refs = &ast.written_refs;
    s.uv(super::slot_of(edge.kind) as u64);
    w.write_ref(s, w.entity(edge.template));
    let args = super::argument_disc(w, edge.args, |_| {});
    s.digest(&args.digest).absorb(args.cause);
    match edge.kind {
        SubstKind::DefaultArg | SubstKind::NttpType => {
            super::write_default_index(ast, s, edge.parameter());
        }
        SubstKind::Deduction => {
            if let Some(extra) = edge.deduction() {
                s.uv(u64::from(extra.encode()));
            } else {
                s.uv(0).indeterminate(FAILURE);
            }
        }
        SubstKind::PartialMatch
        | SubstKind::Satisfaction
        | SubstKind::Alias
        | SubstKind::BaseClause
        | SubstKind::VarInit
        | SubstKind::ConstexprBody => {}
    }
    let target = refs.subst_delegation_key(edge);
    s.opt(target.is_some());
    if let Some(target) = target {
        s.uv(refs.subst_key(target).outcome as u64);
    }
}

fn lookup(w: &mut Walk<'_>, s: &mut Stream, row: &SubstRef) {
    let ast = w.ast;
    let refs = &ast.written_refs;
    s.uv(row.how as u64).uv(u64::from(row.flags));
    // `found` can be present even without a usable `entity`.
    s.opt(row.found.is_some());
    if let Some(found) = row.found {
        w.write_found_ref(s, w.entity(found));
    }
    w.write_ref_opt(s, row.naming_class);
    w.write_ref_opt(s, row.udir);
    // A lookup that selected nothing records every candidate it found, so its
    // namespaces are written as `spec/verify.md` §2.1 rule 2 asks. One with a
    // selection records the route to that selection only: a candidate the
    // destination added and that lost is in no field, and the namespaces' own
    // views are all that differs (`spec/digest.md` §2.5).
    let all_found = row.entity.is_none() && row.found.is_none() && row.how != RefLookup::Builtin;
    s.opt(row.adl.is_some());
    if let Some(id) = row.adl {
        let adl = refs.adl_set_of(id);
        w.write_refs_sorted(s, adl.classes());
        w.write_refs_sorted(s, adl.enums());
        // One entry per mapped scope: the namespaces a rule maps to one
        // key (a namespace the edit split) are that key's entry, their
        // bringers united. Which candidates were found, and in which
        // namespace, stays with the routes below.
        let mut scopes: Vec<(Vec<u8>, Vec<DeclId>)> = Vec::with_capacity(adl.namespaces().len());
        for (ns, bringers) in adl.namespaces_with_bringers() {
            for (view, bringers) in by_view(w, ns, bringers, all_found) {
                let mut key = Stream::new();
                associated(w, &mut key, ns, view);
                s.absorb_stream(&key);
                let key = key.as_bytes();
                if let Some((_, all)) = scopes.iter_mut().find(|(k, _)| k.as_slice() == key) {
                    all.extend_from_slice(&bringers);
                } else {
                    scopes.push((key.to_vec(), bringers));
                }
            }
        }
        let mut namespaces = Vec::with_capacity(scopes.len());
        for (key, bringers) in scopes {
            let mut one = Stream::new();
            one.raw(&key);
            w.write_refs_sorted(&mut one, &bringers);
            s.absorb_stream(&one);
            namespaces.push(one.as_bytes().to_vec());
        }
        namespaces.sort_unstable();
        s.count(namespaces.len());
        for ns in namespaces {
            s.bytes(&ns);
        }
    }
    s.opt(row.routes.is_some());
    if let Some(set) = row.routes {
        s.uv(u64::from(refs.route_flags_of(set)));
        let names = refs.lookup_names_of(set);
        s.count(names.len());
        for &name in names {
            lookup_name(w, s, name);
        }
        let routes = refs.routes_of(set);
        s.count(routes.len());
        for route in routes {
            lookup_route(w, s, route, all_found);
        }
    }
}

/// The view a namespace is written in, with any cause of it: `None` for the
/// namespace's own.
type View = Option<(bool, Option<Cause>)>;

/// The bringers of associated namespace `ns`, by the view it is written in:
/// each bringer's own where `ns` has two views (`by_member`), else the
/// namespace's.
fn by_view(
    w: &mut Walk<'_>,
    ns: DeclId,
    bringers: &[DeclId],
    by_member: bool,
) -> Vec<(View, Vec<DeclId>)> {
    // Where `write_ns_in_view` writes the plain reference there is no view.
    let views = w.probe == 0 && w.ns_rules() && !crate::local::numbering_mode(w);
    let two = by_member
        && views
        && !bringers.is_empty()
        && w.ast.decls.get(ns).kind() == DeclKind::Namespace
        && w.ns_view_keys(ns).len() > 1;
    let mut out: Vec<(View, Vec<DeclId>)> = Vec::new();
    if !two {
        out.push((None, bringers.to_vec()));
        return out;
    }
    for &b in bringers {
        let view = Some(w.entity_view_res(b));
        match out.iter_mut().find(|(v, _)| *v == view) {
            Some((_, all)) => all.push(b),
            None => out.push((view, vec![b])),
        }
    }
    out
}

/// Associated namespace `ns` in `view`; absent for the global namespace.
fn associated(w: &mut Walk<'_>, s: &mut Stream, ns: DeclId, view: View) {
    match view {
        Some((view, cause)) => w.write_ns_in_view(s.opt(true), ns, view, cause),
        None => scope(w, s, ns, None),
    }
}

/// The scope of a route: absent for the global namespace.
fn scope(w: &mut Walk<'_>, s: &mut Stream, decl: DeclId, found: Option<DeclId>) {
    let global = w.ast.decls.get(decl).kind() == DeclKind::TranslationUnit;
    s.opt(!global);
    if !global {
        named(w, s, decl, found);
    }
}

/// `decl`; a namespace is named to find `found` (`spec/digest.md` §3.4) if
/// that is given.
fn named(w: &mut Walk<'_>, s: &mut Stream, decl: DeclId, found: Option<DeclId>) {
    match found {
        Some(f) if w.ast.decls.get(decl).kind() == DeclKind::Namespace => {
            w.write_ns_found(s, decl, &[f]);
        }
        _ => w.write_ref(s, decl),
    }
}

fn lookup_name(w: &mut Walk<'_>, s: &mut Stream, name: DeclName) {
    match w.ast.names.view(name) {
        DeclNameView::Empty => {
            s.uv(0);
        }
        DeclNameView::Identifier(sym) => w.write_sym(s.uv(1), sym),
        DeclNameView::Operator(op) => {
            s.uv(2).uv(u64::from(crate::tables::overloaded_operator::row(&op).tag));
        }
        DeclNameView::Constructor(ty) => w.write_type(s.uv(3), QualType::unqual(ty)),
        DeclNameView::Destructor(ty) => w.write_type(s.uv(4), QualType::unqual(ty)),
        DeclNameView::Conversion(ty) => w.write_type(s.uv(5), ty),
        DeclNameView::LiteralOperator(sym) => w.write_sym(s.uv(6), sym),
        DeclNameView::DeductionGuide(d) => w.write_ref(s.uv(7), w.entity(d)),
    }
}

fn lookup_route(w: &mut Walk<'_>, s: &mut Stream, route: &Route, all_found: bool) {
    let refs = &w.ast.written_refs;
    let found = all_found.then_some(route.found);
    w.write_found_ref(s, w.entity(route.found));
    match route.kind {
        RouteKind::Ordinary { scope: d, .. } => scope(w, s.uv(1), d, found),
        RouteKind::AdlNamespace { ns } => scope(w, s.uv(2), ns, found),
        RouteKind::AdlFriend { class } => w.write_ref(s.uv(3), class),
        RouteKind::Qualified { ns, .. } => scope(w, s.uv(4), ns, found),
        RouteKind::Member { class } => w.write_ref(s.uv(5), class),
    }
    w.write_refs(s, refs.route_udirs(route));
    let steps = refs.qual_steps(route);
    s.count(steps.len());
    for &step in steps {
        match step {
            QualStep::Udir(d) => w.write_ref(s.uv(1), d),
            QualStep::Inline(d) => named(w, s.uv(2), d, found),
            QualStep::AnonRecord(d) => w.write_ref(s.uv(3), d),
        }
    }
}
