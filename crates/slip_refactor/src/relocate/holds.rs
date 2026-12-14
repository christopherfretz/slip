//! Lookup-hold raw fact writer (`FACT_KIND_LOOKUP_HOLDS`, kind 7; `spec/migrate.md`
//! §2.2, Design 227r §2, WP-234).
//!
//! Translates Kiln's lookup-route records (`spec/ast.md` §18.16, WP-3885) across
//! entries, per-specialisation rows (`specs`), substitution rows (`subst_keys`) and
//! token-less selections (`token_less_selections`) directly into [`LookupHoldsFact`]
//! rows. S6 also reads each direct ordinary route in Kiln's dependent
//! definition-time found set. The two facts keep their own requirements.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::assoc::associated_entities_with_bringers;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind, ParamData, TemplLinkKind};
use slip_kiln::kiln::ast::ids::{DeclId, ListId};
use slip_kiln::kiln::ast::names::OverloadedOperator;
use slip_kiln::kiln::ast::written_refs::{
    AdlSet, QualLink, REF_BUILTIN, REF_GROUP, RefLookup, RefQualifier, RefRole, Route as KilnRoute,
    RouteKind as KilnRouteKind, RouteState, SPEC_BUILTIN, SUBST_DEPENDENT, SelectionCoverage,
    SelectionCoverageIndex, SpecRef, SubstRef, WrittenRef, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::source::{ExpansionKind, FileOrigin, Loc, SourceManager, Span};
use slip_model::Digest;
use slip_model::keys::Parent;
use slip_model::migrate::{
    FACT_KIND_UNSELECTED_ORDINARY_LOOKUP, FactRow, HoldClass, HoldRoute, HoldRow, LookupHoldsFact,
    MigrateRule, RouteKind as ModelRouteKind, UnitRef,
};
use slip_model::transform::FileClass;

use super::keyless::{Holder, holder_of, unit_holding};
use super::{FileCache, FriendTies, NsCache, is_synthetic_or_invalid, unit_key_why};

/// Maximum macro-argument unwrapping steps (mirrors `slip_kiln::sites::MAX_STEPS`).
const MAX_MACRO_STEPS: usize = 1 << 16;

/// Which of the four Kiln written-reference tables a row came from (Design 227r §2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RowSource {
    Entry,
    Spec,
    Subst,
    TokenLess,
}

/// One row read from any of the four Kiln tables (entries, `SpecRef`, `SubstRef`,
/// `TokenLessSelection`).
struct RawRow<'a> {
    source: RowSource,
    role: Option<RefRole>,
    qualified: bool,
    entity: Option<DeclId>,
    how: RefLookup,
    adl: Option<&'a AdlSet>,
    /// Route-set state (`NotInScope | Complete | Incomplete`; WP-3959) and routes slice.
    route_state: RouteState,
    routes: &'a [KilnRoute],
    /// `Some(holders)` when Kiln gives holder(s) (entries, `SpecRef`, `SubstRef`, and
    /// token-less rows with `holder = Some(h)` from WP-3957); `None` for token-less rows
    /// where Kiln gives no holder (Design 227r §2.6 rule 5).
    holders: Option<&'a [DeclId]>,
    site_loc: Loc,
    token_span: Option<Span>,
}

/// How a declaration maps to a [`UnitRef`] (Design 227r §2.2).
enum ResolvedUnit {
    Ref(UnitRef),
    /// Content-keyed unit under `--from` (`unit_key_why == Err(None)`).
    ContentKeyed(DeclId),
    /// Held by no declaration (`Holder::Text`).
    Text,
}

#[derive(Debug)]
pub(super) struct LookupFacts {
    holds: BTreeMap<Vec<u8>, LookupHoldsFact>,
    ordinary: BTreeMap<Vec<u8>, LookupHoldsFact>,
    unselected_ordinary: BTreeMap<Vec<u8>, LookupHoldsFact>,
    /// The paired-route rule (`spec/landed/migrate/WP-406.md`): each directive of a route that is
    /// alive on both sides, with the unit the route reaches (`None`: a unit with no
    /// key, which U1 reads as a reached stayer). The directives survey credits them
    /// to the directive's reach, so U1 pairs or retargets it for that unit.
    pub(super) paired_reach: PairedReach,
}

impl LookupFacts {
    pub(super) fn into_rows(self) -> impl Iterator<Item = (Vec<u8>, FactRow)> {
        self.holds
            .into_iter()
            .map(|(file, fact)| (file, fact.into_row()))
            .chain(
                self.ordinary
                    .into_iter()
                    .map(|(file, fact)| (file, fact.into_ordinary_lookup_row())),
            )
            .chain(self.unselected_ordinary.into_iter().map(|(file, fact)| {
                (
                    file,
                    FactRow {
                        kind: FACT_KIND_UNSELECTED_ORDINARY_LOOKUP,
                        payload: fact.to_bytes(),
                    },
                )
            }))
    }
}

/// Extracts `FACT_KIND_LOOKUP_HOLDS` (kind 7) rows per canonical file path from Kiln's
/// written-reference tables (`spec/migrate.md` §2.2, Design 227r §2).
///
/// Must run before `members::collect` because §2.5 records `unkeyed` entries into
/// `ties` for content-keyed / `Holder::Text` holders (and content-keyed namespace-scope
/// directives under `--from`) whose rows have no ADL route.
///
/// # Errors
///
/// Fails closed with `lookup_unknown: ...` under the six rules of Design 227r §2.6 and
/// §2.5 (invalid location on an unkeyed holder).
pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &mut FriendTies,
    selection_coverage: bool,
) -> Result<LookupFacts, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let main_file = unit.main_file().and_then(|f| file_cache.path(f).map(ToOwned::to_owned));
    collect_from_refs(
        ast,
        sm,
        &ast.written_refs,
        main_file.as_deref(),
        rule,
        keys,
        ns_cache,
        file_cache,
        ties,
        selection_coverage,
    )
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "shared extract caches, four Kiln tables, and testable WrittenRefs input"
)]
fn collect_from_refs(
    ast: &Ast,
    sm: &SourceManager,
    refs: &WrittenRefs,
    main_file: Option<&[u8]>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &mut FriendTies,
    selection_coverage: bool,
) -> Result<LookupFacts, String> {
    let mut params: Option<HashMap<DeclId, DeclId>> = None;
    let mut per_file: BTreeMap<Vec<u8>, Vec<HoldRow>> = BTreeMap::new();
    let mut ordinary = BTreeMap::new();
    let mut required = BTreeMap::new();
    let selections = selection_coverage.then(|| Selections::new(ast, sm, refs));
    let mut paired_reach = PairedReach {
        writable_nominees: writable_nominees(ast, sm, refs, file_cache),
        ..PairedReach::default()
    };

    // 1. Main entries (`WrittenRef`).
    for (id, e) in refs.iter() {
        collect_ordinary_definition(
            ast,
            sm,
            refs,
            main_file,
            rule,
            keys,
            ns_cache,
            file_cache,
            &mut params,
            ties,
            id,
            e,
            &mut ordinary,
            &mut per_file,
            &mut paired_reach,
            selections.as_ref().map(|selection| (selection, &mut required)),
        )?;
        let entity = if e.flags & REF_BUILTIN != 0 { None } else { e.entity };
        let how = if e.how == RefLookup::None { e.default_how() } else { e.how };
        let route_state = refs.route_state(id);
        let routes = refs.routes(id);
        let holders =
            if e.flags & REF_GROUP != 0 { refs.holders(id) } else { e.enclosing.as_slice() };
        let row = RawRow {
            source: RowSource::Entry,
            role: Some(e.role),
            qualified: e.qualifier != RefQualifier::NONE,
            entity,
            how,
            adl: refs.adl_set(id),
            route_state,
            routes,
            holders: Some(holders),
            site_loc: e.range.lo,
            token_span: Some(e.range),
        };
        process_row(
            ast,
            sm,
            refs,
            main_file,
            rule,
            keys,
            ns_cache,
            file_cache,
            &mut params,
            ties,
            &row,
            &mut per_file,
            &mut paired_reach,
        )?;
    }

    // 2. Per-specialisation rows (`SpecRef`, §18.13.6).
    for (_, spec_row) in refs.specs() {
        let e = refs.get(spec_row.entry);
        let entity = if spec_row.flags & SPEC_BUILTIN != 0 { None } else { spec_row.entity };
        let how =
            if spec_row.how == RefLookup::None { spec_row.default_how(e) } else { spec_row.how };
        let route_state = refs.spec_route_state(spec_row);
        let routes = refs.spec_routes(spec_row);
        let holders = if e.flags & REF_GROUP != 0 {
            refs.holders(spec_row.entry)
        } else {
            e.enclosing.as_slice()
        };
        let row = RawRow {
            source: RowSource::Spec,
            role: Some(e.role),
            qualified: e.qualifier != RefQualifier::NONE,
            entity,
            how,
            adl: refs.spec_adl_set(spec_row),
            route_state,
            routes,
            holders: Some(holders),
            site_loc: e.range.lo,
            token_span: Some(e.range),
        };
        process_row(
            ast,
            sm,
            refs,
            main_file,
            rule,
            keys,
            ns_cache,
            file_cache,
            &mut params,
            ties,
            &row,
            &mut per_file,
            &mut paired_reach,
        )?;
    }

    // 3. Substitution rows (`SubstRef`, §18.14).
    for (kid, _) in refs.subst_keys() {
        for subst_row in refs.subst_rows(kid) {
            let e = refs.get(subst_row.entry);
            let entity = if subst_row.flags & SPEC_BUILTIN != 0 { None } else { subst_row.entity };
            let how = if subst_row.how == RefLookup::None {
                subst_row.default_how(e)
            } else {
                subst_row.how
            };
            let route_state = refs.subst_route_state(subst_row);
            let routes = refs.subst_routes(subst_row);
            let holders = if e.flags & REF_GROUP != 0 {
                refs.holders(subst_row.entry)
            } else {
                e.enclosing.as_slice()
            };
            let row = RawRow {
                source: RowSource::Subst,
                role: Some(e.role),
                qualified: e.qualifier != RefQualifier::NONE,
                entity,
                how,
                adl: refs.subst_adl_set(subst_row),
                route_state,
                routes,
                holders: Some(holders),
                site_loc: e.range.lo,
                token_span: Some(e.range),
            };
            process_row(
                ast,
                sm,
                refs,
                main_file,
                rule,
                keys,
                ns_cache,
                file_cache,
                &mut params,
                ties,
                &row,
                &mut per_file,
                &mut paired_reach,
            )?;
        }
    }

    // 4. Token-less selections (`TokenLessSelection`, §18.15; WP-3957 `holder`).
    for tl in refs.token_less_selections() {
        let route_state = refs.token_less_route_state(tl);
        let routes = refs.token_less_routes(tl);
        let row = RawRow {
            source: RowSource::TokenLess,
            role: None,
            qualified: false,
            entity: tl.entity,
            how: tl.how,
            adl: refs.token_less_adl_set(tl),
            route_state,
            routes,
            holders: tl.holder.as_ref().map(std::slice::from_ref),
            site_loc: tl.loc,
            token_span: None,
        };
        process_row(
            ast,
            sm,
            refs,
            main_file,
            rule,
            keys,
            ns_cache,
            file_cache,
            &mut params,
            ties,
            &row,
            &mut per_file,
            &mut paired_reach,
        )?;
    }

    // 5. Non-member functions and the classes that bring them (WP-346).
    collect_adl_bringers(
        ast,
        sm,
        main_file,
        keys,
        ns_cache,
        file_cache,
        &mut params,
        ties,
        &mut per_file,
    )?;

    let ordinary = finish(ordinary, "ordinary_lookup_unknown")?;
    let mut unselected_ordinary = BTreeMap::new();
    if selections.is_some() {
        for (file, fact) in &ordinary {
            let keep = required.get(file);
            let rows: Vec<_> = fact
                .rows
                .iter()
                .filter(|row| {
                    keep.is_none_or(|keep| {
                        !keep.contains(&(
                            row.holder.expect("ordinary hold has a holder"),
                            row.routes[0].found,
                        ))
                    })
                })
                .cloned()
                .collect();
            if !rows.is_empty() {
                unselected_ordinary.insert(file.clone(), LookupHoldsFact { rows });
            }
        }
    }
    Ok(LookupFacts {
        holds: finish(per_file, "lookup_unknown")?,
        ordinary,
        unselected_ordinary,
        paired_reach,
    })
}

/// A non-member function under `--from`, an operator or a named function such
/// as `fromJSON(const Value &, T &)`, is found from client code, which Slip never
/// sees, by argument-dependent lookup: an operator expression cannot be
/// qualified, and an unqualified call looks in the namespaces its arguments
/// associate. Lookup finds the function only while it is in the namespace of an
/// entity its arguments associate. Kiln answers the associated entities of each
/// parameter type, with the entities that bring each namespace (`spec/ast.md`
/// §29.2 and §18.16.2), and the bringers of the function's own namespace make one
/// kind 7 `adl_ns` row at its first declaration (class `h_reach`): the function
/// follows them, and stays when they all stay (WP-346). The row is a potential
/// reach, not a use, so it is forward-only: a function that stays for another
/// reason holds none of its bringers, and the fold reports the reach as lost.
/// Every use of the function in the run has its own row (WP-407).
///
/// Kiln's answer covers a dependent parameter type with what every
/// specialisation associates: the class template of a template-id such as
/// `const ErrorOr<T> &`, and the class templates among its own arguments, with
/// inline-namespace transparency (Kiln WP-4808), and for a function parameter
/// pack such as `const Box<Ts> &...` what each element is guaranteed to
/// associate (Kiln WP-4926). It gives nothing for a bare template parameter or
/// a dependent member of an unknown type, so a function whose only tie to its
/// namespace is such a parameter gets no row (the known limit of WP-346).
/// Only the namespaces and their bringers are read, never the associated
/// classes. For a member type of the current instantiation those classes
/// were wrong before Kiln WP-4862 and are empty since (each specialisation has
/// its own classes, `spec/ast.md` §29.2); the namespaces are the same.
///
/// The bringers come only from the parameters every call passes
/// ([dcl.fct.default]): a call can omit a parameter with a default argument,
/// and pass no element of a parameter pack, and then associates nothing
/// through it (WP-356). Kiln's minimum argument count says which parameters
/// those are. When none of them brings the function's namespace, a call finds
/// the function in it only by passing an optional parameter that brings it:
/// an element of a pack before the first defaulted parameter that brings it,
/// or that parameter, which every call passing a later one passes. A call
/// can pass any one of them alone, and every element of a pack brings what
/// Kiln gives for the pack (WP-4926), so each makes a row of its own and
/// every row must hold: the function stays with a bringer of each
/// (WP-363). An allocation or deallocation function is never found by
/// argument-dependent lookup, and a hidden friend is its class's text.
#[allow(clippy::too_many_arguments, reason = "same unit resolution and facts as lookup holds")]
fn collect_adl_bringers(
    ast: &Ast,
    sm: &SourceManager,
    main_file: Option<&[u8]>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    ties: &mut FriendTies,
    out: &mut BTreeMap<Vec<u8>, Vec<HoldRow>>,
) -> Result<(), String> {
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        let fn_decl = match node.kind() {
            DeclKind::Function
                if !matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) =>
            {
                d
            }
            DeclKind::FunctionTemplate => match ast.template_info(d).and_then(|ti| ti.pattern) {
                Some(p) if ast.decls.get(p).kind() == DeclKind::Function => p,
                _ => continue,
            },
            _ => continue,
        };
        if ast.decls.get(fn_decl).name().as_operator().is_some_and(|op| {
            matches!(
                op,
                OverloadedOperator::New
                    | OverloadedOperator::Delete
                    | OverloadedOperator::ArrayNew
                    | OverloadedOperator::ArrayDelete
            )
        }) || node.has(DeclFlags::IMPLICIT)
            || node.has(DeclFlags::INVALID)
            || ast.first(d) != d
            || ast.spec_info(d).is_some()
            || ast.member_spec_info(d).is_some()
            || !is_non_member_function(ast, d)
            || is_hidden_friend(ast, d)
            || !ns_cache.under_from(ast, d)
        {
            continue;
        }
        let Some(ns) = ast.innermost_namespace(d) else { continue };
        let Some(f) = ast.decls.function(fn_decl) else { continue };
        let Some(min_args) = min_args(ast, d) else {
            return Err(format!(
                "lookup_unknown: function {} has no recorded minimum argument count \
                 (`spec/migrate.md` §2.2, kind 7)",
                slip_digest::display_name(ast, d),
            ));
        };
        let alternatives = row_bringers(ast, f.params, ns, min_args);
        if alternatives.is_empty() {
            continue;
        }
        let found = match resolve_decl_unit(ast, sm, keys, ns_cache, file_cache, params, ties, d) {
            ResolvedUnit::Ref(unit) => unit,
            ResolvedUnit::ContentKeyed(_) | ResolvedUnit::Text => {
                return Err(format!(
                    "lookup_unknown: function {} is held by no keyed or keyless unit \
                     (`spec/migrate.md` §2.2, kind 7)",
                    slip_digest::display_name(ast, d),
                ));
            }
        };
        // One row per alternative: rows are all required, so the function
        // stays with a bringer of each, whichever one a call passes.
        let mut at = None;
        for raw in alternatives {
            let mut bringers = Vec::with_capacity(raw.len());
            for b in raw {
                bringers
                    .push(resolve_bringer(ast, sm, keys, ns_cache, file_cache, params, ties, b)?);
            }
            bringers.sort_unstable();
            bringers.dedup();
            if bringers.contains(&found)
                || (is_constant(found) && bringers.iter().any(|&b| is_constant(b)))
            {
                continue;
            }
            let (file, site) = match &at {
                Some(fs) => fs,
                None => at.insert(resolve_site(sm, main_file, file_cache, node.loc())?),
            };
            out.entry(file.clone()).or_default().push(HoldRow {
                class: HoldClass::HReach,
                site: *site,
                holder: None,
                routes: vec![HoldRoute { found, kind: ModelRouteKind::AdlNs { bringers } }],
            });
        }
    }
    Ok(())
}

/// The bringers of function `d`'s namespace `ns` that make its `h_op` rows (see
/// `collect_adl_bringers`), each read from Kiln's associated entities of a
/// parameter's type. Each element is one row's bringers, and every row must
/// hold.
///
/// - Some parameter every call passes brings `ns`: one row, the bringers of
///   all such parameters, which every call associates.
/// - Otherwise a call finds the function in `ns` only by passing an optional
///   parameter that brings it, and passes the parameters as a prefix of the
///   list, a pack's elements possibly none. Every such call passes an element
///   of a pack that brings `ns` and comes before the first defaulted
///   parameter that brings it, or that defaulted parameter, and a call can
///   pass any one of them alone. So each of them is a row, the pack's from
///   what every element brings (Kiln WP-4926). A row that holds another
///   row's bringers is left out: it holds whenever that one does.
fn row_bringers(ast: &Ast, params: ListId, ns: DeclId, min_args: usize) -> Vec<Vec<DeclId>> {
    let mut required: Vec<DeclId> = Vec::new();
    let mut optional: Vec<Vec<DeclId>> = Vec::new();
    let mut counted = 0usize;
    for p in ast.lists.iter::<DeclId>(params) {
        let pack = ast.decls.param(p).is_some_and(|x| x.flags & ParamData::PACK != 0);
        if !pack {
            counted += 1;
        }
        let Some(t) = ast.decls.get(p).ty() else { continue };
        let set = associated_entities_with_bringers(ast, t);
        let Some(i) = set.namespaces.iter().position(|&n| n == ns) else { continue };
        let Some(mut brought) = set.bringers_by_namespace().into_iter().nth(i) else {
            continue;
        };
        if brought.is_empty() {
            continue;
        }
        brought.sort_unstable();
        brought.dedup();
        let defaulted = !pack && counted > min_args;
        if defaulted || pack {
            optional.push(brought);
        } else {
            required.extend(brought);
        }
        if defaulted {
            // The first defaulted parameter that brings `ns`: a call that
            // passes a later parameter passes it, and no parameter after it
            // is required ([dcl.fct.default]/4).
            break;
        }
    }
    if !required.is_empty() {
        required.sort_unstable();
        required.dedup();
        return vec![required];
    }
    optional.sort_unstable();
    optional.dedup();
    let implied = |a: &Vec<DeclId>| {
        optional.iter().any(|b| b != a && b.iter().all(|x| a.binary_search(x).is_ok()))
    };
    optional.iter().filter(|a| !implied(a)).cloned().collect()
}

/// The fewest arguments a call of function `d` passes: Kiln's minimum argument
/// count (`DeclArena::min_args`, [dcl.fct.default]: a parameter with a default
/// argument, and a parameter pack, can be left out), the smallest over the
/// declarations of `d`, since a later declaration can add default arguments
/// ([dcl.fct.default]/4). `None` when Kiln has not recorded it for one of them.
fn min_args(ast: &Ast, d: DeclId) -> Option<usize> {
    let mut min: Option<usize> = None;
    for r in ast.redecls_of(d) {
        let f = match ast.decls.get(r).kind() {
            DeclKind::FunctionTemplate => ast.template_info(r).and_then(|ti| ti.pattern)?,
            _ => r,
        };
        let m = ast.decls.min_args(f)?;
        min = Some(min.map_or(m, |x| x.min(m)));
    }
    min
}

fn finish(
    facts: BTreeMap<Vec<u8>, Vec<HoldRow>>,
    refusal: &'static str,
) -> Result<BTreeMap<Vec<u8>, LookupHoldsFact>, String> {
    let mut out = BTreeMap::new();
    for (file, rows) in facts {
        if rows.is_empty() {
            continue;
        }
        let fact = LookupHoldsFact::from_rows(rows)
            .map_err(|e| format!("{refusal}: invalid lookup fact: {e}"))?;
        out.insert(file, fact);
    }
    Ok(out)
}

thread_local! {
    static PROBE_CENSUS: std::cell::RefCell<Option<ProbeCensus>> =
        const { std::cell::RefCell::new(None) };
}

#[derive(Default)]
struct ProbeCensus {
    admitted: BTreeSet<WrittenRefId>,
    rows: Vec<String>,
}

#[doc(hidden)]
pub fn probe_ordinary(admitted: BTreeSet<WrittenRefId>, run: impl FnOnce()) -> Vec<String> {
    let state = ProbeCensus { admitted, rows: Vec::new() };
    PROBE_CENSUS.with(|slot| assert!(slot.replace(Some(state)).is_none()));
    run();
    PROBE_CENSUS.with(|slot| slot.take().unwrap().rows)
}

#[allow(clippy::too_many_arguments, reason = "diagnostic census of the original kind-35 row")]
fn probe_row(
    ast: &Ast,
    refs: &WrittenRefs,
    id: WrittenRefId,
    candidate: DeclId,
    file: &[u8],
    site: u64,
    holder: UnitRef,
    found: UnitRef,
    owner: DeclId,
    (selected, selections): (Option<&BTreeSet<DeclId>>, &Selections<'_>),
    is_owned: bool,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
) {
    let row = refs.get(id);
    let (mut witnessed, mut ordinary, mut both) = (false, false, false);
    let origin = ast.first(candidate);
    let group = refs.selection_group(ast, &selections.coverage, id).ok();
    for entry in std::iter::once(id).chain(group.into_iter().flat_map(|g| g.twins)) {
        let pattern = refs.get(entry);
        let mut classify = |how, chosen, builtin: bool| {
            witnessed = true;
            if chosen && !builtin {
                ordinary |= how == RefLookup::Unqualified;
                both |= how == RefLookup::Both;
            }
        };
        for found in selections.specs.get(&entry).into_iter().flatten().copied() {
            let how =
                if found.how == RefLookup::None { found.default_how(pattern) } else { found.how };
            let chosen = refs.spec_routes(found).iter().any(|r| {
                matches!(r.kind, KilnRouteKind::Ordinary { .. })
                    && ast.first(r.found) == origin
                    && refs.spec_route_selected(found, r)
            });
            classify(how, chosen, found.flags & SPEC_BUILTIN != 0);
        }
        for found in selections.substs.get(&entry).into_iter().flatten().copied() {
            if found.flags & SUBST_DEPENDENT != 0 {
                continue;
            }
            let how =
                if found.how == RefLookup::None { found.default_how(pattern) } else { found.how };
            let chosen = refs.subst_routes(found).iter().any(|r| {
                matches!(r.kind, KilnRouteKind::Ordinary { .. })
                    && ast.first(r.found) == origin
                    && refs.subst_route_selected(found, r)
            });
            classify(how, chosen, found.flags & SPEC_BUILTIN != 0);
        }
    }
    let k1 = match refs.selection_coverage(ast, &selections.coverage, id) {
        SelectionCoverage::Incomplete(gap) => gap.class(),
        SelectionCoverage::Complete if selected.is_none() => "incomplete-route-join",
        SelectionCoverage::Complete => "-",
    };
    let k3 = match (ordinary, both) {
        (true, true) => "ordinary+both",
        (true, false) => "ordinary",
        (false, true) => "both",
        (false, false) => "-",
    };
    if let Some(selected) = selected {
        assert_eq!(selected.contains(&origin), k3 != "-");
    }
    let k4 =
        is_using_shadow(ast, candidate) && !ns_cache.under_from(ast, ast.strip_shadow(candidate));
    let k5 = refs.template_args(id).is_some();
    let op = row.role == RefRole::Operator;
    let unit_ref = |u| match u {
        UnitRef::Keyed(d) => format!("{d}"),
        UnitRef::Fixed => "fixed".to_owned(),
        UnitRef::Pinned => "pinned".to_owned(),
    };
    let mut decl = Some(owner);
    let mut static_assert = false;
    for _ in 0..128 {
        let Some(d) = decl else { break };
        if ast.decls.get(d).kind() == DeclKind::StaticAssert {
            static_assert = true;
            break;
        }
        decl = ast.decls.lexical_ctx(d).filter(|&p| p != d);
    }
    PROBE_CENSUS.with_borrow_mut(|probe| {
        let Some(probe) = probe else { return };
        let k2 = if static_assert {
            "static_assert"
        } else if !is_owned {
            "unowned_definition"
        } else if matches!(keys.key_id(owner), Err(slip_digest::query::NoKey::ContentKeyed)) {
            "content_keyed"
        } else if !probe.admitted.contains(&id) {
            "no_admitted_set"
        } else {
            "-"
        };
        let path = file.iter().map(|b| format!("{b:02x}")).collect::<String>();
        probe.rows.push(format!(
            "{path}\t{site}\t{}\t{}\t{}\t{k1}\t{k2}\t{k3}\t{}\t{}\t{}",
            unit_ref(holder),
            unit_ref(found),
            if op { "operator" } else { "named" },
            u8::from(k4),
            u8::from(k5),
            u8::from(witnessed),
        ));
    });
}

/// One observer's completed selection rows indexed by written entry.
struct Selections<'a> {
    coverage: SelectionCoverageIndex,
    specs: HashMap<WrittenRefId, Vec<&'a SpecRef>>,
    substs: HashMap<WrittenRefId, Vec<&'a SubstRef>>,
}

impl<'a> Selections<'a> {
    fn new(ast: &Ast, sm: &SourceManager, refs: &'a WrittenRefs) -> Self {
        let mut specs: HashMap<_, Vec<_>> = HashMap::new();
        for (_, row) in refs.specs() {
            specs.entry(row.entry).or_default().push(row);
        }
        let mut substs: HashMap<_, Vec<_>> = HashMap::new();
        for (key, _) in refs.subst_keys() {
            for row in refs.subst_rows(key) {
                substs.entry(row.entry).or_default().push(row);
            }
        }
        Self { coverage: refs.selection_coverage_index(ast, sm), specs, substs }
    }

    fn witnessed(&self, ast: &Ast, refs: &WrittenRefs, id: WrittenRefId) -> bool {
        let group = refs.selection_group(ast, &self.coverage, id).ok();
        std::iter::once(id).chain(group.into_iter().flat_map(|g| g.twins)).any(|entry| {
            self.specs.contains_key(&entry)
                || self
                    .substs
                    .get(&entry)
                    .is_some_and(|rows| rows.iter().any(|row| row.flags & SUBST_DEPENDENT == 0))
        })
    }

    fn ordinary_found(
        &self,
        ast: &Ast,
        refs: &WrittenRefs,
        id: WrittenRefId,
    ) -> Option<BTreeSet<DeclId>> {
        if refs.selection_coverage(ast, &self.coverage, id) != SelectionCoverage::Complete {
            return None;
        }
        let group = refs.selection_group(ast, &self.coverage, id).ok()?;
        let mut selected = BTreeSet::new();
        for entry in std::iter::once(id).chain(group.twins) {
            let pattern = refs.get(entry);
            for row in self.specs.get(&entry).into_iter().flatten().copied() {
                if row.flags & SPEC_BUILTIN != 0 {
                    continue;
                }
                let how =
                    if row.how == RefLookup::None { row.default_how(pattern) } else { row.how };
                Self::observe(
                    ast,
                    how,
                    row.entity,
                    refs.spec_routes(row),
                    |route| refs.spec_route_selected(row, route),
                    &mut selected,
                )?;
            }
            for row in self.substs.get(&entry).into_iter().flatten().copied() {
                if row.flags & (SPEC_BUILTIN | SUBST_DEPENDENT) != 0 {
                    continue;
                }
                let how =
                    if row.how == RefLookup::None { row.default_how(pattern) } else { row.how };
                Self::observe(
                    ast,
                    how,
                    row.entity,
                    refs.subst_routes(row),
                    |route| refs.subst_route_selected(row, route),
                    &mut selected,
                )?;
            }
        }
        Some(selected)
    }

    fn observe(
        ast: &Ast,
        how: RefLookup,
        entity: Option<DeclId>,
        routes: &[KilnRoute],
        selects: impl Fn(&KilnRoute) -> bool,
        selected: &mut BTreeSet<DeclId>,
    ) -> Option<()> {
        if !matches!(how, RefLookup::Unqualified | RefLookup::Both) {
            return (entity.is_some() || how == RefLookup::Builtin).then_some(());
        }
        let mut ordinary = routes
            .iter()
            .filter(|route| matches!(route.kind, KilnRouteKind::Ordinary { .. }) && selects(route))
            .peekable();
        ordinary.peek()?;
        selected.extend(ordinary.map(|route| ast.first(route.found)));
        Some(())
    }
}

type RequiredOrdinary = BTreeMap<Vec<u8>, BTreeSet<(UnitRef, UnitRef)>>;

/// Preserves each ordinary candidate supplied by the template definition.
/// The ADL bit allows additional candidates at instantiation and leaves this
/// early set intact. A candidate found in the enclosing namespaces is a pair
/// of kind 35; one found through using-directives that are not in the
/// holder's or the candidate's own text is kind 7's `ord_udir` row, so the
/// directives stay on the same side as well (WP-346).
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "same unit resolution and facts as lookup holds; one pass over one row's routes"
)]
fn collect_ordinary_definition(
    ast: &Ast,
    sm: &SourceManager,
    refs: &WrittenRefs,
    main_file: Option<&[u8]>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    ties: &mut FriendTies,
    id: WrittenRefId,
    row: &WrittenRef,
    out: &mut BTreeMap<Vec<u8>, Vec<HoldRow>>,
    holds: &mut BTreeMap<Vec<u8>, Vec<HoldRow>>,
    paired_reach: &mut PairedReach,
    mut selection: Option<(&Selections<'_>, &mut RequiredOrdinary)>,
) -> Result<(), String> {
    if !matches!(row.role, RefRole::Expr | RefRole::Operator) || row.qualifier != RefQualifier::NONE
    {
        return Ok(());
    }
    if PROBE_CENSUS.with_borrow(Option::is_some)
        && let Some((selections, _)) = selection.as_ref()
        && selections.witnessed(ast, refs, id)
        && let Ok((file, site)) = resolve_site(sm, main_file, file_cache, row.range.lo)
    {
        let path = file.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let role = if row.role == RefRole::Operator { "operator" } else { "named" };
        PROBE_CENSUS.with_borrow_mut(|probe| {
            probe.as_mut().unwrap().rows.push(format!("witness\t{path}\t{site}\t{role}"));
        });
    }
    let Some(found) = refs.found_at_definition(id).filter(|set| set.how == RefLookup::Unqualified)
    else {
        return Ok(());
    };
    let refuses =
        |cause: &str| format!("ordinary_lookup_unknown: {:?}: {cause}", sm.line_col(row.range.lo));
    // `(found, the explicit using-directives of its route)`: empty for a route in
    // the enclosing namespaces (inline namespaces and the implicit directive of an
    // unnamed namespace included), else every directive of the path (WP-346).
    let mut candidates: Vec<(DeclId, Vec<DeclId>)> = Vec::new();
    for candidate in found.decls {
        if !is_non_member_function(ast, candidate.decl)
            || !ns_cache.under_from(ast, candidate.found)
        {
            continue;
        }
        let routes = refs
            .pattern_ord_routes(id, candidate.decl)
            .ok_or_else(|| refuses("definition candidate has no ordinary route record"))?;
        for route in routes.iter().filter(|route| route.found == candidate.found) {
            let KilnRouteKind::Ordinary { scope, .. } = route.kind else { continue };
            let udirs: Vec<DeclId> = refs
                .route_udirs(route)
                .iter()
                .copied()
                .filter(|&d| !ast.decls.get(d).has(DeclFlags::IMPLICIT))
                .collect();
            if udirs.is_empty()
                && !(ast.decls.get(scope).kind() == DeclKind::Namespace
                    && ns_cache.under_from(ast, scope))
            {
                // Block scope: the declaration is in the holder's own text.
                continue;
            }
            if !candidates.iter().any(|(f, ds)| *f == candidate.found && *ds == udirs) {
                candidates.push((candidate.found, udirs));
            }
        }
    }
    if candidates.is_empty() {
        return Ok(());
    }
    let selected = selection.as_ref().and_then(|(selections, _)| {
        selections.ordinary_found(ast, refs, id).filter(|selected| {
            // Raw found origins distinguish using-shadows from direct candidates.
            // An ordinary selection that cannot be joined conservatively keeps the baseline.
            selected.iter().all(|picked| found.decls.iter().any(|c| ast.first(c.found) == *picked))
        })
    });
    // A named call that argument-dependent lookup cannot extend, written in
    // editable text, is the requalifier's (§11.3 class N), as kind 7 leaves such a
    // row unheld, unless its route to a candidate the move can carry passes
    // through a block-scope directive under `--from` (`holds_block_route`, WP-346).
    let requalifiable =
        row.role == RefRole::Expr && !found.adl() && is_editable_token(sm, file_cache, row.range);
    let holders =
        if row.flags & REF_GROUP != 0 { refs.holders(id) } else { row.enclosing.as_slice() };
    if holders.is_empty() {
        return Err(refuses("definition lookup has no holder"));
    }
    let (file, site) = resolve_site(sm, main_file, file_cache, row.range.lo)
        .map_err(|_| refuses("definition lookup has no file location"))?;
    let holder_units = holders
        .iter()
        .map(|&decl| {
            let owner = if row.role == RefRole::Operator { refs.text_owner(decl) } else { decl };
            let holder = holder_of(ast, keys, params, Some(owner));
            match resolve_holder(ast, sm, keys, ns_cache, file_cache, ties, &holder) {
                ResolvedUnit::Ref(unit) => Ok(unit),
                _ => Err(refuses("definition lookup endpoint has no canonical namespace unit")),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    for (candidate, udirs) in candidates {
        let required = selected.as_ref().is_none_or(|rows| rows.contains(&ast.first(candidate)));
        // A using-shadow's unit is the using-declaration that introduced it.
        let found = resolve_found(ast, sm, keys, ns_cache, file_cache, params, ties, candidate)
            .map_err(|cause| refuses(&cause))?;
        // The units of the route's directives. A namespace-scope directive under
        // `--from` is content-keyed: it stays (`pinned`) with an `unkeyed` entry at
        // its text, as kind 7 records it.
        let mut directives: Vec<UnitRef> = Vec::with_capacity(udirs.len());
        let mut pinned_texts: Vec<DeclId> = Vec::new();
        for &udir in &udirs {
            match resolve_decl_unit(ast, sm, keys, ns_cache, file_cache, params, ties, udir) {
                ResolvedUnit::Ref(unit) => directives.push(unit),
                ResolvedUnit::ContentKeyed(text) => {
                    pinned_texts.push(text);
                    directives.push(UnitRef::Pinned);
                }
                ResolvedUnit::Text => {
                    return Err(refuses(
                        "definition lookup uses a directive held by no declaration",
                    ));
                }
            }
        }
        directives.sort_unstable();
        directives.dedup();
        if requalifiable
            && !udirs.is_empty()
            && !holds_block_route(ast, sm, ns_cache, file_cache, candidate, &udirs)
            && !is_using_shadow(ast, candidate)
        {
            continue;
        }
        // The paired-route rule (WP-406): a route whose directives U1 pairs reaches `found` on either
        // side, so it ties nothing; U1 is told the directives reach `found`.
        if is_paired_route(
            ast,
            sm,
            rule,
            ns_cache,
            file_cache,
            &udirs,
            &paired_reach.writable_nominees,
        ) {
            credit_paired_route(&udirs, found, paired_reach);
            continue;
        }
        for (&holder, &owner) in holder_units.iter().zip(holders) {
            // A directive in the holder's or the candidate's own text adds no endpoint.
            let others: Vec<UnitRef> =
                directives.iter().copied().filter(|&d| d != holder && d != found).collect();
            let all_constant =
                is_constant(holder) && is_constant(found) && others.iter().all(|&d| is_constant(d));
            if all_constant || (holder == found && others.is_empty()) {
                continue;
            }
            if others.is_empty() {
                if PROBE_CENSUS.with_borrow(Option::is_some) {
                    let audit_owner =
                        if row.role == RefRole::Operator { refs.text_owner(owner) } else { owner };
                    let is_owned = file_cache
                        .expansion_file(sm, ast.decls.get(audit_owner).loc())
                        .is_some_and(|(_, class)| class == FileClass::Owned);
                    probe_row(
                        ast,
                        refs,
                        id,
                        candidate,
                        &file,
                        site,
                        holder,
                        found,
                        owner,
                        (
                            selected.as_ref(),
                            selection.as_ref().expect("selection enabled in census").0,
                        ),
                        is_owned,
                        keys,
                        ns_cache,
                    );
                }
                if required && let Some((_, required)) = &mut selection {
                    required.entry(file.clone()).or_default().insert((holder, found));
                }
                out.entry(file.clone()).or_default().push(HoldRow {
                    class: HoldClass::HDep,
                    site,
                    holder: Some(holder),
                    routes: vec![HoldRoute { found, kind: ModelRouteKind::OrdNs }],
                });
                continue;
            }
            // Kind 7's `ord_udir(found, {d1..dn}, holder)`: the candidate, every
            // directive of the path and the holder on one side (WP-245, WP-346).
            for &text in &pinned_texts {
                ties.unkeyed_by_text.entry(text).or_default().insert((
                    slip_digest::display_name(ast, candidate),
                    "definition lookup through a using-directive under --from".to_owned(),
                ));
            }
            holds.entry(file.clone()).or_default().push(HoldRow {
                class: HoldClass::HDep,
                site,
                holder: Some(holder),
                routes: vec![HoldRoute {
                    found,
                    kind: ModelRouteKind::OrdUdir { directives: directives.clone() },
                }],
            });
        }
    }
    Ok(())
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "direct translation of Design 227r §2.3-§2.6 for one row"
)]
fn process_row(
    ast: &Ast,
    sm: &SourceManager,
    refs: &WrittenRefs,
    main_file: Option<&[u8]>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    ties: &mut FriendTies,
    row: &RawRow<'_>,
    out: &mut BTreeMap<Vec<u8>, Vec<HoldRow>>,
    paired_reach: &mut PairedReach,
) -> Result<(), String> {
    // Design 227r kind 7 holds cover unqualified / ADL function, operator,
    // literal-operator, and token-less selections only. Skip the two new
    // Kiln route-set families added at `89a60edbe`:
    // - Kiln WP-4142: namespace-qualified rows (`qualified` or `how == Qualified`),
    //   including entity-less/dependent qualified rows whose `how` is `None`;
    // - Kiln WP-4163: unqualified namespace and namespace-alias rows
    //   (`Nns`, `UsingDirective`, `NamespaceAlias`).
    if row.qualified
        || row.how == RefLookup::Qualified
        || matches!(
            row.role,
            Some(RefRole::Nns | RefRole::UsingDirective | RefRole::NamespaceAlias)
        )
    {
        return Ok(());
    }
    // WP-4536 also records ordinary routes for types and values. Those
    // written names go to P0. Kind 7 holds non-member function selections,
    // with the existing separate rules for operators and implicit uses.
    if row.how == RefLookup::Unqualified
        && row.adl.is_none()
        && row.source != RowSource::TokenLess
        && !matches!(row.role, Some(RefRole::Operator | RefRole::UdSuffix))
        && row.entity.is_some_and(|ent| !is_non_member_function(ast, ent))
    {
        return Ok(());
    }
    // Design 227r §2.6 rules 1–4.
    let routes = match row.route_state {
        // Rule 1: a route set that is present and not `ROUTES_COMPLETE`.
        RouteState::Incomplete => {
            return Err(format!(
                "lookup_unknown: {} has an incomplete route set (missing ROUTES_COMPLETE; \
                 `spec/migrate.md` §2.2, kind 7)",
                row_label(ast, row),
            ));
        }
        RouteState::Complete => {
            if row.routes.is_empty() {
                // Member, builtin, or a complete lookup miss (Kiln WP-4730).
                // An empty complete set has no route to constrain.
                return Ok(());
            }
            row.routes
        }
        RouteState::NotInScope => {
            // Rule 2: `how ∈ {Adl, Both}` (after `default_how`) and no route set.
            if matches!(row.how, RefLookup::Adl | RefLookup::Both) {
                return Err(format!(
                    "lookup_unknown: {} was found by {:?} with no route set \
                     (`spec/migrate.md` §2.2, kind 7)",
                    row_label(ast, row),
                    row.how,
                ));
            }
            // Rule 3: ADL set present (`adl.is_some()`), `how` not Member/Qualified/Injected/Builtin,
            // and no route set.
            if row.adl.is_some()
                && !matches!(
                    row.how,
                    RefLookup::Member
                        | RefLookup::Qualified
                        | RefLookup::Injected
                        | RefLookup::Builtin
                )
            {
                return Err(format!(
                    "lookup_unknown: {} carries an ADL set (how={:?}) with no route set \
                     (`spec/migrate.md` §2.2, kind 7)",
                    row_label(ast, row),
                    row.how,
                ));
            }
            // Rule 4: Operator or UdSuffix, entity a non-member function, how != Qualified, no route set.
            if matches!(row.role, Some(RefRole::Operator | RefRole::UdSuffix))
                && row.how != RefLookup::Qualified
                && row.entity.is_some_and(|ent| is_non_member_function(ast, ent))
            {
                return Err(format!(
                    "lookup_unknown: {} selects non-member function with no route set \
                     (`spec/migrate.md` §2.2, kind 7)",
                    row_label(ast, row),
                ));
            }
            return Ok(());
        }
    };

    // Design 227r §2.3: decide whether this row gets a hold and its class.
    let Some(class) =
        classify_hold(ast, sm, refs, keys, ns_cache, file_cache, params, ties, row, routes)?
    else {
        return Ok(());
    };
    // A paired ordinary route preserves this replay's winning operator. Its
    // placement still affects ADL at other instantiations, including their
    // discarded deductions. Keep the existing mixed hold for such replays.
    let keep_dependent_adl = class == HoldClass::HOp
        && matches!(row.source, RowSource::Spec | RowSource::Subst)
        && routes.iter().any(|r| matches!(r.kind, KilnRouteKind::AdlNamespace { .. }));

    // Design 227r §2.4: translate holder-independent routes first, checking for any
    // always-alive route that drops the entire row.
    let mut adl_routes: Vec<HoldRoute> = Vec::new();
    // `(found, passes_bold, the route's explicit directives, entry first)`.
    let mut ord_pending: Vec<(UnitRef, bool, Vec<DeclId>)> = Vec::new();

    for route in routes {
        match route.kind {
            KilnRouteKind::AdlFriend { .. }
            | KilnRouteKind::Qualified { .. }
            | KilnRouteKind::Member { .. } => {
                // AdlFriend: always alive (the class is associated wherever it is, and the
                // friend's text is the class's).
                // Qualified (WP-4142) and Member (WP-4537): outside Design 227r kind 7.
                return Ok(());
            }
            KilnRouteKind::AdlNamespace { ns } => {
                let f =
                    resolve_found(ast, sm, keys, ns_cache, file_cache, params, ties, route.found)
                        .map_err(|cause| {
                        format!("lookup_unknown: {cause} (`spec/migrate.md` §2.2, kind 7)")
                    })?;
                let set = row.adl.ok_or_else(|| {
                    format!(
                        "lookup_unknown: {} has an AdlNamespace route with no ADL set \
                         (`spec/migrate.md` §2.2, kind 7)",
                        row_label(ast, row),
                    )
                })?;
                let raw_bringers = set.bringers(ns);
                if raw_bringers.is_empty() {
                    // Rule 6: A1 broken.
                    return Err(format!(
                        "lookup_unknown: {} has associated namespace {} with no bringer \
                         (`spec/migrate.md` §2.2, kind 7)",
                        row_label(ast, row),
                        slip_digest::display_name(ast, ns),
                    ));
                }
                let mut bringers: Vec<UnitRef> = Vec::with_capacity(raw_bringers.len());
                for &b in raw_bringers {
                    let br = resolve_bringer(ast, sm, keys, ns_cache, file_cache, params, ties, b)?;
                    bringers.push(br);
                }
                bringers.sort_unstable();
                bringers.dedup();
                if bringers.contains(&f)
                    || (is_constant(f) && bringers.iter().any(|&b| is_constant(b)))
                {
                    return Ok(());
                }
                adl_routes.push(HoldRoute { found: f, kind: ModelRouteKind::AdlNs { bringers } });
            }
            KilnRouteKind::Ordinary { scope, udir: _, path: _ } => {
                // WP-3961 (`refs.route_udirs(route)`): collect explicit using-directives on
                // the path. Implicit unnamed-namespace directives (`DeclFlags::IMPLICIT`,
                // `[namespace.unnamed]/1`) have no separate declaration and move with the
                // unnamed namespace's members (Ruling #2). Every explicit directive of the
                // path is held (WP-245, DU-1: `ord_udir` holds the whole path, so a chain
                // of 2+ no longer fails closed).
                let explicit_udirs: Vec<DeclId> = refs
                    .route_udirs(route)
                    .iter()
                    .copied()
                    .filter(|&d| !ast.decls.get(d).has(DeclFlags::IMPLICIT))
                    .collect();
                let eff_udir = explicit_udirs.first().copied();
                if eff_udir.is_none() && ast.decls.get(scope).kind().is_function() {
                    // Block scope: the declaration is in the holder's own text -> always alive.
                    return Ok(());
                }
                let f =
                    resolve_found(ast, sm, keys, ns_cache, file_cache, params, ties, route.found)
                        .map_err(|cause| {
                        format!("lookup_unknown: {cause} (`spec/migrate.md` §2.2, kind 7)")
                    })?;
                if !keep_dependent_adl
                    && is_paired_route(
                        ast,
                        sm,
                        rule,
                        ns_cache,
                        file_cache,
                        &explicit_udirs,
                        &paired_reach.writable_nominees,
                    )
                {
                    // The paired-route rule (WP-406): alive on both sides, so the row is alive.
                    credit_paired_route(&explicit_udirs, f, paired_reach);
                    return Ok(());
                }
                let passes_bold = scope_passes_bold_test(ast, ns_cache, rule, scope);
                if eff_udir.is_none() && f == UnitRef::Fixed && passes_bold {
                    // MR2: bold test must never pass for a `found` under `--from` without a
                    // directive (any such declaration maps to `Keyed`/`Pinned`, never `Fixed`).
                    debug_assert!(
                        !ns_cache.under_from(
                            ast,
                            if is_using_shadow(ast, route.found) {
                                ast.shadow_using(route.found).unwrap_or(route.found)
                            } else {
                                route.found
                            },
                        ),
                        "MR2: bold test passed for a found declaration under --from without a directive: {}",
                        slip_digest::display_name(ast, route.found),
                    );
                    // Bold test: scope encloses the holder post-image on both sides -> always alive.
                    return Ok(());
                }
                ord_pending.push((f, passes_bold, explicit_udirs));
            }
        }
    }

    if ord_pending.is_empty() {
        // ADL-only row (needs no holder).
        let (file, site) = resolve_site(sm, main_file, file_cache, row.site_loc)?;
        out.entry(file).or_default().push(HoldRow {
            class,
            site,
            holder: None,
            routes: adl_routes,
        });
        return Ok(());
    }

    // At least one ordinary route survived holder-independent checks: a holder is needed.
    // Rule 5: token-less row needing a holder that Kiln does not give.
    let Some(raw_holders) = row.holders else {
        return Err(format!(
            "lookup_unknown: token-less {} has an ordinary route but Kiln gives no holder \
             (`spec/migrate.md` §2.2, kind 7)",
            row_label(ast, row),
        ));
    };

    let holder_values: Vec<Holder> = if raw_holders.is_empty() {
        vec![Holder::Text]
    } else {
        raw_holders.iter().map(|&h| holder_of(ast, keys, params, Some(h))).collect()
    };

    for holder_val in holder_values {
        let mut pin_holder: Option<Option<DeclId>> = None;
        let h = match resolve_holder(ast, sm, keys, ns_cache, file_cache, ties, &holder_val) {
            ResolvedUnit::Ref(u) => u,
            ResolvedUnit::ContentKeyed(w) => {
                // Design 227r §2.5: content-keyed holder.
                if !adl_routes.is_empty() {
                    let (file, site) = resolve_site(sm, main_file, file_cache, row.site_loc)?;
                    out.entry(file).or_default().push(HoldRow {
                        class,
                        site,
                        holder: None,
                        routes: adl_routes.clone(),
                    });
                    continue;
                }
                if !row.site_loc.is_valid() {
                    return Err(format!(
                        "lookup_unknown: {} has a content-keyed holder and no valid location \
                         (`spec/migrate.md` §2.2, kind 7)",
                        row_label(ast, row),
                    ));
                }
                pin_holder = Some(Some(w));
                UnitRef::Pinned
            }
            ResolvedUnit::Text => {
                // Design 227r §2.5: `Holder::Text` holder.
                if !adl_routes.is_empty() {
                    let (file, site) = resolve_site(sm, main_file, file_cache, row.site_loc)?;
                    out.entry(file).or_default().push(HoldRow {
                        class,
                        site,
                        holder: None,
                        routes: adl_routes.clone(),
                    });
                    continue;
                }
                if !row.site_loc.is_valid() {
                    return Err(format!(
                        "lookup_unknown: {} is held by no declaration and has no valid location \
                         (`spec/migrate.md` §2.2, kind 7)",
                        row_label(ast, row),
                    ));
                }
                pin_holder = Some(None);
                UnitRef::Pinned
            }
        };

        let mut ord_routes: Vec<HoldRoute> = Vec::with_capacity(ord_pending.len());
        let mut pin_udirs: Vec<DeclId> = Vec::new();
        let mut always_alive = false;
        let mut always_alive_without_udir_pin = false;

        for (f, passes_bold, udirs) in &ord_pending {
            let (f, passes_bold) = (*f, *passes_bold);
            if udirs.is_empty() {
                if f == UnitRef::Fixed {
                    if is_constant(h) {
                        always_alive = true;
                        always_alive_without_udir_pin = true;
                        break;
                    }
                    ord_routes
                        .push(HoldRoute { found: UnitRef::Fixed, kind: ModelRouteKind::OrdNs });
                } else {
                    if f == h || (is_constant(f) && is_constant(h)) {
                        always_alive = true;
                        always_alive_without_udir_pin = true;
                        break;
                    }
                    ord_routes.push(HoldRoute { found: f, kind: ModelRouteKind::OrdNs });
                }
            } else {
                // Every directive of the path, entry first (WP-245).
                let mut ds: Vec<UnitRef> = Vec::with_capacity(udirs.len());
                let mut route_pins: Vec<DeclId> = Vec::new();
                let mut dropped = false;
                for &udir_decl in udirs {
                    match resolve_decl_unit(
                        ast, sm, keys, ns_cache, file_cache, params, ties, udir_decl,
                    ) {
                        ResolvedUnit::Ref(u) => ds.push(u),
                        ResolvedUnit::ContentKeyed(w) => {
                            if !adl_routes.is_empty() {
                                // Stricter disjunction: drop this ordinary directive route when an
                                // ADL route already exists rather than pinning the directive's root.
                                dropped = true;
                                break;
                            }
                            route_pins.push(w);
                            ds.push(UnitRef::Pinned);
                        }
                        ResolvedUnit::Text => {
                            // Rule 6: directive at `Holder::Text`.
                            return Err(format!(
                                "lookup_unknown: {} uses a using-directive held by no declaration \
                                 (`spec/migrate.md` §2.2, kind 7)",
                                row_label(ast, row),
                            ));
                        }
                    }
                }
                if dropped {
                    continue;
                }
                pin_udirs.extend(route_pins);
                let all_one = |u: UnitRef| ds.iter().all(|&d| d == u);
                let all_constant = ds.iter().all(|&d| is_constant(d));
                if f == UnitRef::Fixed && passes_bold {
                    // Row 6: the directives stand in for the found declaration.
                    if all_one(h) || (all_constant && is_constant(h)) {
                        always_alive = true;
                        break;
                    }
                    if let [d] = ds[..] {
                        ord_routes.push(HoldRoute { found: d, kind: ModelRouteKind::OrdNs });
                    } else {
                        // A chain: its least directive unit stands in for `found`, and
                        // every directive is held (`ord_udir(d, {d1..dn}, h)`).
                        ds.sort_unstable();
                        ds.dedup();
                        ord_routes.push(HoldRoute {
                            found: ds[0],
                            kind: ModelRouteKind::OrdUdir { directives: ds },
                        });
                    }
                } else {
                    // Row 7: `ord_udir(f, {d1..dn}, h)`.
                    if (is_constant(f) && all_constant && is_constant(h)) || (f == h && all_one(h))
                    {
                        always_alive = true;
                        break;
                    }
                    ds.sort_unstable();
                    ds.dedup();
                    ord_routes.push(HoldRoute {
                        found: f,
                        kind: ModelRouteKind::OrdUdir { directives: ds },
                    });
                }
            }
        }

        // Commit `unkeyed` pins for content-keyed / `Holder::Text` holders (§2.5) and
        // content-keyed namespace-scope using-directives under `--from` whose `Pinned`
        // assumption was relied upon.
        let label = row_label(ast, row);
        if let Some(opt_w) = pin_holder {
            let cause = "ordinary lookup hold for a holder with no unit key".to_owned();
            match opt_w {
                Some(w) => {
                    ties.unkeyed_by_text.entry(w).or_default().insert((label.clone(), cause));
                }
                None => {
                    ties.unkeyed_at.push((row.site_loc, label.clone(), cause));
                }
            }
        }
        if !always_alive_without_udir_pin {
            for w in pin_udirs {
                let cause =
                    "ordinary lookup hold through a using-directive under --from".to_owned();
                ties.unkeyed_by_text.entry(w).or_default().insert((label.clone(), cause));
            }
        }

        if always_alive {
            continue;
        }

        let mut routes_out = adl_routes.clone();
        routes_out.extend(ord_routes);
        let has_ord = routes_out
            .iter()
            .any(|r| matches!(r.kind, ModelRouteKind::OrdNs | ModelRouteKind::OrdUdir { .. }));
        let (file, site) = resolve_site(sm, main_file, file_cache, row.site_loc)?;
        out.entry(file).or_default().push(HoldRow {
            class,
            site,
            holder: has_ord.then_some(h),
            routes: routes_out,
        });
    }

    Ok(())
}

/// Whether a named call's route to `found` through `udirs` is held rather than
/// left to the requalifier (WP-346): `found` is in editable text, so the move can
/// carry it, and the route passes through a block-scope using-directive under
/// `--from`. That directive is the holder's own text and names `found`'s
/// namespace. Moving `found` alone can change what the directive brings beside
/// it (a found set split between the sides), which no single spelling of the
/// call or of the directive's target (WP-343) restores. A namespace-scope
/// directive is U1's (with R4), one outside `--from` leaves the call to the
/// requalifier, and a `found` in read-only text never moves.
fn holds_block_route(
    ast: &Ast,
    sm: &SourceManager,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    found: DeclId,
    udirs: &[DeclId],
) -> bool {
    udirs.iter().any(|&d| {
        let node = ast.decls.get(d);
        !node.has(DeclFlags::IMPLICIT)
            && node.ctx().is_some_and(|c| ast.decls.get(c).kind().is_function())
            && ns_cache.under_from(ast, d)
    }) && is_editable_loc(sm, file_cache, ast.decls.get(found).loc())
}

/// The paired-route rule (`spec/landed/migrate/WP-406.md`): an ordinary route through
/// `udirs` reaches its found declaration whether that moves or stays, because
/// U1 pairs every one of its directives (`using namespace ::<to>…;` after it) or
/// retargets it. True iff the path has a directive and each one is:
///
/// - a using-directive Kiln wrote (not implicit, not synthetic) nominating a
///   namespace under `--from`, so U1 decides it;
/// - at namespace scope (through linkage specifications and `export`), in a
///   namespace neither under `--from` nor under `--to`: there the old and the
///   image nominee are both visible as if declared in the same enclosing
///   namespace ([namespace.udir]/2), so the image found set is the pre-image one
///   element for element;
/// - written in owned, editable text outside a macro, with every nominee
///   piece naming a namespace directly, where U1 can write its edit.
///
/// A block-scope, read-only, macro-written or alias-spelled directive, or one
/// in a namespace that moves, keeps its route tie. U1 can still decline
/// a pair it is told of; then the pair's reached movers are pinned by its
/// refusal or verify reports the found set the image lost.
fn is_paired_route(
    ast: &Ast,
    sm: &SourceManager,
    rule: &MigrateRule,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    udirs: &[DeclId],
    writable_nominees: &BTreeSet<DeclId>,
) -> bool {
    !udirs.is_empty()
        && udirs.iter().all(|&d| {
            writable_nominees.contains(&d)
                && is_paired_directive(ast, sm, rule, ns_cache, file_cache, d)
        })
}

/// Read the nominee's terminal name and every linked qualifier piece from
/// Kiln. Require a directly named namespace for each piece, as U1 does. The
/// `using` keyword can be file text even when a nominee piece is a macro.
fn writable_nominees(
    ast: &Ast,
    sm: &SourceManager,
    refs: &WrittenRefs,
    file_cache: &mut FileCache<'_>,
) -> BTreeSet<DeclId> {
    let mut all = BTreeMap::new();
    for (id, written) in refs.iter().filter(|(_, written)| written.role == RefRole::UsingDirective)
    {
        let Some(directive) = written.enclosing else { continue };
        if ast.decls.get(directive).kind() != DeclKind::UsingDirective {
            continue;
        }
        let plain = |loc: Loc| loc.is_valid() && !loc.is_macro();
        let mut cur = id;
        let accepted = loop {
            let written = refs.get(cur);
            if !written
                .found
                .or(written.entity)
                .is_some_and(|decl| ast.decls.get(decl).kind() == DeclKind::Namespace)
                || !plain(written.range.lo)
                || !plain(written.range.hi)
                || !is_editable_token(sm, file_cache, written.range)
            {
                break false;
            }
            match written.qualifier.link() {
                QualLink::None => break true,
                QualLink::Global => {
                    break refs
                        .global_colon(cur)
                        .is_some_and(|loc| plain(loc) && is_editable_loc(sm, file_cache, loc));
                }
                QualLink::Entry(next) => cur = next,
                QualLink::Specifier => break false,
            }
        };
        *all.entry(directive).or_insert(true) &= accepted;
    }
    all.into_iter().filter_map(|(d, accepted)| accepted.then_some(d)).collect()
}

fn is_paired_directive(
    ast: &Ast,
    sm: &SourceManager,
    rule: &MigrateRule,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    d: DeclId,
) -> bool {
    let node = ast.decls.get(d);
    if node.kind() != DeclKind::UsingDirective
        || node.has(DeclFlags::IMPLICIT)
        || is_synthetic_or_invalid(ast, d)
    {
        return false;
    }
    let Some(target) = ast.using_target(d) else { return false };
    if ast.decls.get(target).kind() != DeclKind::Namespace || !ns_cache.under_from(ast, target) {
        return false;
    }
    let mut cur = node.ctx();
    for _ in 0..64 {
        let Some(ctx) = cur else { break };
        match ast.decls.get(ctx).kind() {
            DeclKind::LinkageSpec | DeclKind::Export => cur = ast.decls.get(ctx).ctx(),
            DeclKind::TranslationUnit => break,
            DeclKind::Namespace => {
                let path = ns_cache
                    .canonical_path(ast, ctx)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, ctx));
                if path.starts_with(&rule.from) || path.starts_with(&rule.to) {
                    return false;
                }
                break;
            }
            _ => return false,
        }
    }
    let loc = node.loc();
    !loc.is_macro() && is_editable_loc(sm, file_cache, loc)
}

/// What the paired-route rule (WP-406) hands on: the found units credited to each
/// paired directive's reach (for the directives survey) and how many routes it judged
/// alive (the survey counter `m4.survey.paired_routes`).
#[derive(Debug, Default)]
pub(super) struct PairedReach {
    writable_nominees: BTreeSet<DeclId>,
    /// `(directive, found unit)`: `None` for a pinned (content-keyed) found unit.
    pub(super) reach: Vec<(DeclId, Option<Digest>)>,
    /// Routes judged alive on both sides: kind-35 definition routes and kind-7 rows.
    pub(super) routes: u64,
}

/// Credits `found` to the reach of every directive of a paired route (WP-406), and
/// counts the route.
fn credit_paired_route(udirs: &[DeclId], found: UnitRef, paired_reach: &mut PairedReach) {
    paired_reach.routes += 1;
    let unit = match found {
        UnitRef::Keyed(k) => Some(k),
        UnitRef::Pinned => None,
        // Outside `--from`: never moves, and U1 does not count it.
        UnitRef::Fixed => return,
    };
    paired_reach.reach.extend(udirs.iter().map(|&d| (d, unit)));
}

/// Design 227r §2.3: returns `Some(class)` if `row` gets a hold, `None` if it is a
/// requalifier's row.
#[allow(clippy::too_many_arguments, reason = "extract caches")]
fn classify_hold(
    ast: &Ast,
    sm: &SourceManager,
    refs: &WrittenRefs,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    ties: &mut FriendTies,
    row: &RawRow<'_>,
    routes: &[KilnRoute],
) -> Result<Option<HoldClass>, String> {
    if matches!(row.role, Some(RefRole::Operator | RefRole::UdSuffix)) {
        return Ok(Some(HoldClass::HOp));
    }
    if row.source == RowSource::TokenLess {
        return Ok(Some(HoldClass::HImp));
    }
    if !row.token_span.is_some_and(|sp| is_editable_token(sm, file_cache, sp)) {
        return Ok(Some(HoldClass::HRo));
    }
    if routes.iter().any(|r| is_using_shadow(ast, r.found)) {
        return Ok(Some(HoldClass::HEnt));
    }
    let Some(ent) = row.entity else {
        return Ok(Some(HoldClass::HEnt));
    };
    let entity_is_keyed = !is_hidden_friend(ast, ent)
        && matches!(
            resolve_decl_unit(ast, sm, keys, ns_cache, file_cache, params, ties, ent),
            ResolvedUnit::Ref(UnitRef::Keyed(_))
        );
    if !entity_is_keyed {
        return Ok(Some(HoldClass::HEnt));
    }
    // WP-234 F8 (Design 227r §2.3): every non-shadow route's `found` must be a declaration of
    // `entity` itself (or the primary template when `entity` is a specialisation of it). Fail
    // closed with `lookup_unknown` otherwise rather than handing a mismatched row to the
    // requalifier.
    if let Some(bad) = routes.iter().find(|r| !found_matches_entity(ast, keys, r.found, ent)) {
        return Err(format!(
            "lookup_unknown: {} has route found={} that is not a declaration of entity {} \
             (`spec/migrate.md` §2.2, kind 7)",
            row_label(ast, row),
            slip_digest::display_name(ast, bad.found),
            slip_digest::display_name(ast, ent),
        ));
    }
    match row.how {
        RefLookup::Adl => match row.source {
            RowSource::Spec | RowSource::Subst => Ok(Some(HoldClass::HDep)),
            RowSource::Entry => Ok(Some(HoldClass::HNamed)),
            RowSource::TokenLess => Ok(Some(HoldClass::HImp)),
        },
        // A named call that the requalifier would spell, found through a
        // block-scope using-directive under `--from`, is held like any other route
        // (`holds_block_route`, WP-346).
        RefLookup::Unqualified | RefLookup::Both
            if routes.iter().any(|r| {
                holds_block_route(ast, sm, ns_cache, file_cache, r.found, refs.route_udirs(r))
            }) =>
        {
            Ok(Some(HoldClass::HEnt))
        }
        RefLookup::Unqualified | RefLookup::Both => Ok(None),
        other => Err(format!(
            "lookup_unknown: {} has non-empty routes with unexpected how={other:?} \
             (`spec/migrate.md` §2.2, kind 7)",
            row_label(ast, row),
        )),
    }
}

/// Design 227r §2.4 bold test: `scope` is the translation unit, or a namespace whose
/// path is `rule.to` or a proper prefix of `rule.to` (so it encloses the holder
/// post-image whichever side it lands on).
fn scope_passes_bold_test(
    ast: &Ast,
    ns_cache: &mut NsCache<'_>,
    rule: &MigrateRule,
    scope: DeclId,
) -> bool {
    match ast.decls.get(scope).kind() {
        DeclKind::TranslationUnit => true,
        DeclKind::Namespace => {
            ns_cache.canonical_path(ast, scope).is_some_and(|path| rule.to.starts_with(&path))
        }
        _ => false,
    }
}

/// Design 227r §2.2: `UnitRef` is constant when `σ = S` under every plan (`fixed` or `pinned`).
fn is_constant(u: UnitRef) -> bool {
    matches!(u, UnitRef::Fixed | UnitRef::Pinned)
}

fn is_using_shadow(ast: &Ast, d: DeclId) -> bool {
    matches!(ast.decls.get(d).kind(), DeclKind::UsingShadow | DeclKind::ConstructorUsingShadow)
}

/// True iff non-shadow `found` is a declaration of `ent` (or of the primary template when
/// `ent` is a template specialisation; Design 227r §2.3, WP-234 F8).
fn found_matches_entity(ast: &Ast, keys: &Keys<'_>, found: DeclId, ent: DeclId) -> bool {
    let fe = keys.entity(found);
    let ee = keys.entity(ent);
    if fe == ee {
        return true;
    }
    ast.spec_info(ee).is_some_and(|(_, si)| keys.entity(si.template) == fe)
}

/// True iff every redeclaration of `d` is an undeclared friend (a hidden friend).
fn is_hidden_friend(ast: &Ast, d: DeclId) -> bool {
    let first = ast.first(d);
    ast.redecls_of(first).all(|r| ast.decls.get(r).misc().friend() == FriendKind::Undeclared)
}

/// True iff `ent` is a non-member function (not a class method / constructor / destructor /
/// conversion / compiler built-in; mirrors Kiln C1).
fn is_non_member_function(ast: &Ast, ent: DeclId) -> bool {
    if ast.decls.builtin_id(ent).is_some() {
        return false;
    }
    let kind = ast.decls.get(ent).kind();
    let is_fn = match kind {
        DeclKind::Function => true,
        DeclKind::FunctionTemplate => ast
            .template_info(ent)
            .and_then(|ti| ti.pattern)
            .is_some_and(|p| ast.decls.get(p).kind() == DeclKind::Function),
        _ => false,
    };
    if !is_fn {
        return false;
    }
    !ast.decls.get(ent).ctx().is_some_and(|c| {
        matches!(
            ast.decls.get(c).kind(),
            DeclKind::CXXRecord
                | DeclKind::ClassTemplateSpecialization
                | DeclKind::ClassTemplatePartialSpecialization
        )
    })
}

/// True iff `span` is written in editable (owned) file text outside a macro body
/// (tier 0 file token or tier 1 macro-argument token in an owned file; mirrors
/// `slip_kiln::sites::Sites::written`).
fn is_editable_token(sm: &SourceManager, file_cache: &mut FileCache<'_>, span: Span) -> bool {
    is_editable_loc(sm, file_cache, span.lo)
        && (!span.hi.is_valid() || is_editable_loc(sm, file_cache, span.hi))
}

fn is_editable_loc(sm: &SourceManager, file_cache: &mut FileCache<'_>, mut loc: Loc) -> bool {
    let mut steps = 0usize;
    while let Some(e) = sm.expansion_info(loc) {
        if e.kind != ExpansionKind::MacroArg {
            break;
        }
        if steps == MAX_MACRO_STEPS {
            return false;
        }
        loc = sm.immediate_spelling_loc(loc);
        steps += 1;
    }
    if !loc.is_valid() || loc.is_macro() {
        return false;
    }
    if sm.is_written_in_scratch_space(loc) {
        return false;
    }
    let Some((fid, _)) = sm.offset_of(loc) else {
        return false;
    };
    if sm.file_origin(fid) == FileOrigin::Virtual {
        return false;
    }
    file_cache.class(fid) == FileClass::Owned
}

/// Resolves `Route.found` to a [`UnitRef`] (Design 227r §2.1, §2.2, §2.6 rule 6).
/// If `found` is a using-shadow, uses `Ast::shadow_using`; the target is never consulted.
#[allow(clippy::too_many_arguments, reason = "extract caches")]
fn resolve_found(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    ties: &mut FriendTies,
    found: DeclId,
) -> Result<UnitRef, String> {
    let decl = if is_using_shadow(ast, found) {
        ast.shadow_using(found).ok_or_else(|| {
            format!(
                "using-shadow {} has no using-declaration in Kiln",
                slip_digest::display_name(ast, found),
            )
        })?
    } else {
        found
    };
    match resolve_decl_unit(ast, sm, keys, ns_cache, file_cache, params, ties, decl) {
        ResolvedUnit::Ref(u) => Ok(u),
        ResolvedUnit::Text | ResolvedUnit::ContentKeyed(_) => Err(format!(
            "found declaration {} is held by no keyed or keyless unit",
            slip_digest::display_name(ast, decl),
        )),
    }
}

/// Resolves an ADL bringer to a [`UnitRef`] (Design 227r §2.2, §2.6 rule 6).
#[allow(clippy::too_many_arguments, reason = "extract caches")]
fn resolve_bringer(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    ties: &mut FriendTies,
    bringer: DeclId,
) -> Result<UnitRef, String> {
    match resolve_decl_unit(ast, sm, keys, ns_cache, file_cache, params, ties, bringer) {
        ResolvedUnit::Ref(u) => Ok(u),
        ResolvedUnit::Text | ResolvedUnit::ContentKeyed(_) => Err(format!(
            "lookup_unknown: ADL bringer {} is held by no declaration \
             (`spec/migrate.md` §2.2, kind 7)",
            slip_digest::display_name(ast, bringer),
        )),
    }
}

/// Maps declaration `d` via [`unit_holding`] and [`resolve_holder`] (Design 227r §2.2).
#[allow(clippy::too_many_arguments, reason = "extract caches")]
fn resolve_decl_unit(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    ties: &mut FriendTies,
    d: DeclId,
) -> ResolvedUnit {
    let h = unit_holding(ast, keys, params, d);
    resolve_holder(ast, sm, keys, ns_cache, file_cache, ties, &h)
}

/// Maps a [`Holder`] to a [`ResolvedUnit`] (Design 227r §2.2).
fn resolve_holder(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &mut FriendTies,
    holder: &Holder,
) -> ResolvedUnit {
    match *holder {
        Holder::Outside => ResolvedUnit::Ref(UnitRef::Fixed),
        Holder::Text => ResolvedUnit::Text,
        Holder::Unit(w) => {
            if !ns_cache.under_from(ast, w) {
                return ResolvedUnit::Ref(UnitRef::Fixed);
            }
            // WP-234 F1 (Design 195-K §4.4, Variant 4b): a `c_linkage`-keyed entity,
            // using-declaration, or namespace alias under `--from` that is not owned (declared
            // in a read-only dependency file) has no fold entity in `OwnershipFact` (`made` and
            // `fixed` omit kinds whose key no namespace rule changes, and `ownership.rs` only
            // records owned plain units). Treat it as `Pinned` (`σ = S`) so `classify_hold`
            // (§2.3) classifies the row as `h_ent` and `resolve_found` writes `found = pinned`
            // (never an unknown `Keyed` id). Narrowed back once the requalification engine
            // handles `c_linkage` rows.
            let no_fold_entity_if_unowned =
                matches!(
                    ast.decls.get(w).kind(),
                    DeclKind::Using | DeclKind::UsingEnum | DeclKind::NamespaceAlias
                ) || keys.key(w).is_ok_and(|k| k.parent == Parent::CLinkage);
            if no_fold_entity_if_unowned && !keys.owned(w) {
                return ResolvedUnit::Ref(UnitRef::Pinned);
            }
            match unit_key_why(ast, sm, keys, file_cache, w) {
                Ok(key) => ResolvedUnit::Ref(UnitRef::Keyed(key)),
                Err(Some(cause)) => {
                    ties.label(ast, w, &cause);
                    ResolvedUnit::Ref(UnitRef::Pinned)
                }
                Err(None) => ResolvedUnit::ContentKeyed(w),
            }
        }
    }
}

/// Resolves a row's site location to `(canonical_file_path, byte_offset)`.
fn resolve_site(
    sm: &SourceManager,
    main_file: Option<&[u8]>,
    file_cache: &mut FileCache<'_>,
    loc: Loc,
) -> Result<(Vec<u8>, u64), String> {
    if loc.is_valid() {
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        if let Some((fid, off)) = sm.offset_of(exp)
            && let Some(path) = file_cache.path(fid)
        {
            return Ok((path.to_vec(), u64::from(off)));
        }
    }
    if let Some(mf) = main_file {
        return Ok((mf.to_vec(), 0));
    }
    Err("lookup_unknown: hold row has no valid file location (`spec/migrate.md` §2.2, kind 7)"
        .to_owned())
}

fn row_label(ast: &Ast, row: &RawRow<'_>) -> String {
    match row.entity {
        Some(ent) => slip_digest::display_name(ast, ent),
        None => match row.role {
            Some(r) => format!("<{}>", r.spelling()),
            None => "<token-less>".to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
    use slip_kiln::kiln::ast::decl::FnSpec;
    use slip_kiln::kiln::ast::ids::{QualType, TypeId};
    use slip_kiln::kiln::ast::names::DeclName;
    use slip_kiln::kiln::ast::types::{ExcSpec, FuncInfo, TypeContext};
    use slip_kiln::kiln::ast::written_refs::{QualPath, ROUTES_COMPLETE, WrittenRef, WrittenRefId};
    use slip_kiln::kiln::source::symbol::Interner;
    use slip_kiln::kiln::source::{FileId, Overlay, SourceManager, Span};
    use slip_model::transform::Ownership;

    use super::*;

    #[test]
    fn wp406_paired_route_retains_the_pinned_part_of_the_nominee() {
        let directive = DeclId::new(1);
        let mut paired = PairedReach::default();
        credit_paired_route(&[directive], UnitRef::Pinned, &mut paired);
        assert_eq!(paired.routes, 1);
        assert_eq!(paired.reach, [(directive, None)]);
    }

    /// Helper: builds a minimal synthetic AST with `namespace legacy { void f(); }` and
    /// one `WrittenRef` entry configured by `configure`.
    fn run_hand_built_entry(
        role: RefRole,
        how: RefLookup,
        flags: u8,
        configure: impl FnOnce(&mut Ast, &mut WrittenRefs, DeclId, DeclId, WrittenRefId),
    ) -> Result<LookupFacts, String> {
        let interner = Arc::new(Interner::new());
        let leg_sym = interner.intern("legacy");
        let f_sym = interner.intern("f");
        let mut ast = Ast::new(interner, TypeContext::default());
        let tu = ast.tu;
        let void_ty = QualType::unqual(TypeId::VOID);
        let legacy_ns = AstBuilder::new(&mut ast).namespace(
            DeclHead::new(tu, DeclName::ident(leg_sym), Loc::INVALID),
            false,
            None,
        );
        let f_decl = AstBuilder::new(&mut ast).function(
            DeclHead::new(legacy_ns, DeclName::ident(f_sym), Loc::INVALID),
            DeclKind::Function,
            void_ty,
            FnSpec::default(),
            None,
        );
        let mut refs = WrittenRefs::default();
        refs.set_on(true);
        let id = refs
            .push(WrittenRef {
                range: Span::new(Loc::INVALID, Loc::INVALID),
                entity: Some(f_decl),
                found: None,
                enclosing: Some(tu),
                qualifier: RefQualifier::NONE,
                role,
                flags,
                // Kiln WP-3933 (`would-be-dep`, #1090): none in these rows.
                extra_flags: 0,
                how,
            })
            .expect("push written ref");
        configure(&mut ast, &mut refs, legacy_ns, f_decl, id);

        let sm = SourceManager::new();
        let sp = |_: FileId| Vec::new();
        let input = slip_digest::Input { ast: &ast, sm: &sm, subject_path: &sp, inclusions: None };
        let mut keys = Keys::new(&input);
        let migrate_rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mut ns_cache = NsCache::new(&migrate_rule);
        let ownership = Ownership { owned: Vec::new(), readonly: Vec::new(), rebuilt: Vec::new() };
        let mut file_cache = FileCache::new(&ownership, &sp);
        let mut ties = FriendTies::default();
        collect_from_refs(
            &ast,
            &sm,
            &refs,
            Some(b"/src/main.cpp"),
            &migrate_rule,
            &mut keys,
            &mut ns_cache,
            &mut file_cache,
            &mut ties,
            false,
        )
    }

    /// Design 227r §5 mutant 13 ("2.6 rule 2 skipped | a unit test on a hand-built table"):
    /// a row with `how ∈ {Adl, Both}`, NO route set, NO ADL set, and role `Expr` (so rules
    /// 1, 3 and 4 do NOT fire) MUST fail closed with `lookup_unknown` via rule 2.
    #[test]
    fn adl_hold_rule2_how_adl_or_both_without_routes_fails_closed() {
        for how in [RefLookup::Adl, RefLookup::Both] {
            let err = run_hand_built_entry(RefRole::Expr, how, 0, |_, _, _, _, _| {})
                .expect_err("rule 2 must fail closed");
            assert!(
                err.starts_with("lookup_unknown:"),
                "rule 2 ({how:?}) must report lookup_unknown: {err}"
            );
        }
    }

    /// Design 227r §5 / F1 §7 `incomplete_routes` (also kills mutant 9): a row whose route
    /// set lacks `ROUTES_COMPLETE` (even with an empty route slice!) MUST fail closed with
    /// `lookup_unknown` via rule 1.
    #[test]
    fn adl_hold_incomplete_routes_hand_built_fails_closed() {
        let err = run_hand_built_entry(
            RefRole::Expr,
            RefLookup::Unqualified,
            0,
            |_, refs, _ns, _f, id| {
                let rs = refs.intern_routes(&[], &[], 0);
                refs.set_routes(id, rs);
            },
        )
        .expect_err("rule 1 must fail closed on incomplete route set");
        assert!(
            err.starts_with("lookup_unknown:") && err.contains("ROUTES_COMPLETE"),
            "rule 1 must report lookup_unknown: {err}"
        );
    }

    /// Design 227r §2.6 rule 3 & rule 4 on hand-built tables:
    /// - rule 3: `adl.is_some()`, `how = Unqualified`, no route set -> `lookup_unknown`;
    /// - rule 4: `role = Operator`, non-member function, `how = Unqualified`, no route set -> `lookup_unknown`.
    #[test]
    fn adl_hold_rules_3_and_4_hand_built_fail_closed() {
        let err3 = run_hand_built_entry(
            RefRole::Expr,
            RefLookup::Unqualified,
            0,
            |_, refs, ns, _f, id| {
                refs.set_adl(id, AdlSet::new(&[ns], &[], &[]));
            },
        )
        .expect_err("rule 3 must fail closed");
        assert!(err3.starts_with("lookup_unknown:"), "rule 3: {err3}");

        let err4 =
            run_hand_built_entry(RefRole::Operator, RefLookup::Unqualified, 0, |_, _, _, _, _| {})
                .expect_err("rule 4 must fail closed");
        assert!(err4.starts_with("lookup_unknown:"), "rule 4: {err4}");
    }

    /// WP-234 F8 (Design 227r §2.3): on a non-shadow, editable, keyed-entity row, every
    /// route's `found` must be a declaration of `entity` itself. A mismatched `found` / `entity`
    /// MUST fail closed with `lookup_unknown:` instead of being handed to the requalifier.
    #[test]
    fn adl_hold_f8_mismatched_found_entity_fails_closed() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("synthetic_f8_main.cpp");
        let path_bytes = path.as_os_str().as_encoded_bytes().to_vec();
        let mut ov = Overlay::new();
        ov.create(&path, Arc::from(b"namespace legacy { void f(); void g(); }\n".as_slice()))
            .unwrap();
        let sm = SourceManager::new();
        sm.set_overlay(Arc::new(ov));
        let fid = sm.load_regular_file(&path).unwrap();
        let loc = sm.loc(fid, 0);

        let interner = Arc::new(Interner::new());
        let leg_sym = interner.intern("legacy");
        let f_sym = interner.intern("f");
        let g_sym = interner.intern("g");
        let mut ast = Ast::new(interner, TypeContext::default());
        let tu = ast.tu;
        let fn_ty = ast.types.function(
            QualType::unqual(TypeId::VOID),
            &[],
            FuncInfo::default(),
            ExcSpec::None,
        );
        let legacy_ns = AstBuilder::new(&mut ast).namespace(
            DeclHead::new(tu, DeclName::ident(leg_sym), loc),
            false,
            None,
        );
        let f_decl = AstBuilder::new(&mut ast).function(
            DeclHead::new(legacy_ns, DeclName::ident(f_sym), loc),
            DeclKind::Function,
            fn_ty,
            FnSpec::default(),
            None,
        );
        let g_decl = AstBuilder::new(&mut ast).function(
            DeclHead::new(legacy_ns, DeclName::ident(g_sym), loc),
            DeclKind::Function,
            fn_ty,
            FnSpec::default(),
            None,
        );

        let run_with_found = |found_decl: DeclId| {
            let mut refs = WrittenRefs::default();
            refs.set_on(true);
            let id = refs
                .push(WrittenRef {
                    range: Span::new(loc, loc),
                    entity: Some(f_decl),
                    found: Some(found_decl),
                    enclosing: Some(g_decl),
                    qualifier: RefQualifier::NONE,
                    role: RefRole::Expr,
                    flags: 0,
                    // Kiln WP-3933 (`would-be-dep`, #1090): none in these rows.
                    extra_flags: 0,
                    how: RefLookup::Unqualified,
                })
                .expect("push written ref");
            let ord =
                KilnRouteKind::Ordinary { scope: legacy_ns, udir: None, path: QualPath::EMPTY };
            let rs = refs.intern_routes(
                &[],
                &[KilnRoute { kind: ord, found: found_decl }],
                ROUTES_COMPLETE,
            );
            refs.set_routes(id, rs);

            let pb = path_bytes.clone();
            let sp = move |f: FileId| if f == fid { pb.clone() } else { Vec::new() };
            let ownership =
                Ownership { owned: vec![path_bytes.clone()], readonly: vec![], rebuilt: vec![] };
            let ro_files = slip_digest::ReadOnlyFiles::new(Some(&ownership), &sm, &sp);
            let input =
                slip_digest::Input { ast: &ast, sm: &sm, subject_path: &sp, inclusions: None };
            let mut keys = Keys::with_read_only(&input, slip_digest::ReadOnly::files(&ro_files));
            let migrate_rule = MigrateRule::parse("legacy", "acme").unwrap();
            let (mut ns_cache, mut file_cache, mut ties) = (
                NsCache::new(&migrate_rule),
                FileCache::new(&ownership, &sp),
                FriendTies::default(),
            );
            collect_from_refs(
                &ast,
                &sm,
                &refs,
                Some(&path_bytes),
                &migrate_rule,
                &mut keys,
                &mut ns_cache,
                &mut file_cache,
                &mut ties,
                false,
            )
        };

        // Control: matching `found == f_decl` is accepted as a requalifier's row (no hold).
        let ok = run_with_found(f_decl).expect("matching found == entity must succeed").holds;
        assert!(ok.is_empty(), "requalifier's row should produce no hold: {ok:?}");

        // F8: mismatched `found == g_decl` while `entity == f_decl` MUST fail closed.
        let err = run_with_found(g_decl).expect_err("mismatched found != entity must fail closed");
        assert!(
            err.starts_with("lookup_unknown:") && err.contains("not a declaration of entity"),
            "F8 must report lookup_unknown for mismatched found/entity: {err}"
        );
    }

    #[test]
    fn wp425_complete_selection_keeps_only_the_selected_ordinary_candidate() {
        use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

        let definitions = "
namespace legacy {
struct First {};
struct Second {};
bool operator==(First, First);
bool operator==(Second, Second);
template<class T> bool compare(T x) { return x == x; }
}
";
        for (label, call, keys, selected, expected) in [
            ("builtin", "legacy::compare(1)", true, true, 2),
            ("user", "legacy::compare(legacy::First{})", true, true, 1),
            ("open-world", "legacy::compare(1)", true, false, 0),
            ("incomplete", "legacy::compare(1)", false, true, 0),
        ] {
            let source = format!("{definitions}\nbool check() {{ return {call}; }}");
            let snippet =
                Snippet { files: &[("m.cpp", &source)], main: "m.cpp", include: &[], std: "c++20" };
            let extra = Extra { subst_keys_off: !keys, ..Extra::default() };
            parse_with_tables(&snippet, &extra, |parsed| {
                assert_eq!(parsed.errors, 0, "{label}: {}", parsed.diagnostics);
                let ast = parsed.ast;
                let sm = parsed.sm;
                let path = b"/src/m.cpp";
                let subject_path = |file| {
                    if file == parsed.main_file { path.to_vec() } else { Vec::new() }
                };
                let input =
                    slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
                let rule = MigrateRule::parse("legacy", "acme").unwrap();
                let ownership =
                    Ownership { owned: vec![path.to_vec()], readonly: vec![], rebuilt: vec![] };
                let mut keys = Keys::new(&input);
                let facts = collect_from_refs(
                    ast,
                    sm,
                    &ast.written_refs,
                    Some(path),
                    &rule,
                    &mut keys,
                    &mut NsCache::new(&rule),
                    &mut FileCache::new(&ownership, &subject_path),
                    &mut FriendTies::default(),
                    selected,
                )
                .unwrap();
                assert_eq!(facts.ordinary[path.as_slice()].rows.len(), 2, "{label}");
                let removed = facts
                    .unselected_ordinary
                    .get(path.as_slice())
                    .map_or(0, |fact| fact.rows.len());
                assert_eq!(removed, expected, "{label}");
            })
            .unwrap();
        }
    }

    #[test]
    fn wp319_definition_time_routes_require_a_record() {
        use slip_kiln::kiln::ast::written_refs::{FoundDecl, REF_DEPENDENT};

        // Spec §2.2 kind 35 and WP-321: calls and operators require the same
        // definition-time route evidence.
        for role in [RefRole::Expr, RefRole::Operator] {
            let err = run_hand_built_entry(
                role,
                RefLookup::Unqualified,
                REF_DEPENDENT,
                |_, refs, _, function, id| {
                    let found = FoundDecl { decl: function, found: function };
                    let set = refs.intern_found(&[found], RefLookup::Unqualified, 0);
                    refs.set_found(id, set);
                },
            )
            .expect_err("missing Ordinary route must refuse");
            assert_eq!(
                err,
                "ordinary_lookup_unknown: None: definition candidate has no ordinary route record",
                "{role:?}"
            );
        }
    }

    #[test]
    fn wp321_definition_time_operator_without_a_prototype_owner_fails_closed() {
        use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

        let source = "namespace helper { template<class T> T value(); }
namespace legacy {
struct Num {};
int operator*(Num);
template<class T, class F = bool (*)(decltype(*::helper::value<T>()))> bool unnamed();
template<class T, class F = bool (*)(decltype(*::helper::value<T>()) arg)> bool named();
}
";
        let snippet =
            Snippet { files: &[("m.cpp", source)], main: "m.cpp", include: &[], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let ast = parsed.ast;
            let sm = parsed.sm;
            let recorded = &ast.written_refs;
            let operators: Vec<_> = recorded
                .iter()
                .filter(|(_, row)| row.role == RefRole::Operator)
                .filter_map(|(id, row)| {
                    recorded.found_at_definition(id).map(|found| (id, row, found))
                })
                .collect();
            assert_eq!(operators.len(), 2);
            let path = b"/src/m.cpp";
            let subject_path = |f| if f == parsed.main_file { path.to_vec() } else { Vec::new() };
            let input =
                slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let ownership =
                Ownership { owned: vec![path.to_vec()], readonly: vec![], rebuilt: vec![] };
            for (id, row, found) in operators {
                let param = row.enclosing.expect("prototype parameter");
                assert!(recorded.prototype_param_owner(param).is_some());
                // Keep the producer's operator row and routes but withhold the owner link.
                let mut refs = WrittenRefs::default();
                refs.set_on(true);
                let entry = refs.push(*row).unwrap();
                let set = refs.intern_found(found.decls, found.how, found.flags);
                refs.set_found(entry, set);
                for candidate in found.decls {
                    let routes = recorded.pattern_ord_routes(id, candidate.decl).unwrap();
                    let route_set = refs.intern_routes(&[], routes, ROUTES_COMPLETE);
                    refs.note_pattern_ord_routes(entry, candidate.decl, route_set);
                }
                let mut keys = Keys::new(&input);
                let mut ns = NsCache::new(&rule);
                let mut files = FileCache::new(&ownership, &subject_path);
                let mut ties = FriendTies::default();
                let mut out = BTreeMap::new();
                let got = collect_ordinary_definition(
                    ast,
                    sm,
                    &refs,
                    Some(path),
                    &rule,
                    &mut keys,
                    &mut ns,
                    &mut files,
                    &mut None,
                    &mut ties,
                    entry,
                    row,
                    &mut out,
                    &mut BTreeMap::new(),
                    &mut PairedReach::default(),
                    None,
                );
                let err = got.expect_err("an unowned prototype must refuse");
                let cause = "definition lookup endpoint has no canonical namespace unit";
                let loc = sm.line_col(row.range.lo);
                assert_eq!(err, format!("ordinary_lookup_unknown: {loc:?}: {cause}"));
                assert!(ties.unkeyed_at.is_empty());
                assert!(out.is_empty());
            }
        })
        .unwrap();
    }

    #[test]
    fn wp319_definition_time_candidate_without_a_direct_route_adds_no_edge() {
        use slip_kiln::kiln::ast::written_refs::{FoundDecl, REF_DEPENDENT};

        let got = run_hand_built_entry(
            RefRole::Expr,
            RefLookup::Unqualified,
            REF_DEPENDENT,
            |_, refs, _, function, id| {
                let found = FoundDecl { decl: function, found: function };
                let set = refs.intern_found(&[found], RefLookup::Unqualified, 0);
                refs.set_found(id, set);
                let routes = refs.intern_routes(&[], &[], ROUTES_COMPLETE);
                refs.note_pattern_ord_routes(id, function, routes);
            },
        )
        .expect("recorded candidate without a direct route is outside the rule");
        assert!(got.ordinary.is_empty());
    }

    #[test]
    fn wp319_definition_time_shadow_without_a_using_declaration_refuses() {
        use slip_kiln::kiln::ast::written_refs::{FoundDecl, REF_DEPENDENT};

        let err = run_hand_built_entry(
            RefRole::Expr,
            RefLookup::Unqualified,
            REF_DEPENDENT,
            |ast, refs, namespace, function, id| {
                let name = ast.decls.get(function).name();
                let shadow = AstBuilder::new(ast).using_shadow(
                    DeclHead::new(namespace, name, Loc::INVALID),
                    function,
                    None,
                );
                let found = FoundDecl { decl: function, found: shadow };
                let set = refs.intern_found(&[found], RefLookup::Unqualified, 0);
                refs.set_found(id, set);
                let kind =
                    KilnRouteKind::Ordinary { scope: namespace, udir: None, path: QualPath::EMPTY };
                let routes =
                    refs.intern_routes(&[], &[KilnRoute { kind, found: shadow }], ROUTES_COMPLETE);
                refs.note_pattern_ord_routes(id, function, routes);
            },
        )
        .expect_err("shadow without its introducer must refuse");
        assert_eq!(
            err,
            "ordinary_lookup_unknown: None: using-shadow legacy::f has no using-declaration in Kiln"
        );
    }

    /// WP-234 MR2: even when `scope` passes `scope_passes_bold_test` (e.g. rule
    /// `legacy => legacy::sub`, where `legacy` is a proper prefix of `to`), a `found` under
    /// `--from` without a directive NEVER resolves to `UnitRef::Fixed`, so the §2.4 bold test
    /// NEVER drops the row as always-alive.
    #[test]
    #[allow(clippy::too_many_lines, reason = "hand-built synthetic AST and SourceManager fixture")]
    fn adl_hold_mr2_bold_test_never_passes_for_found_under_from() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("synthetic_mr2_main.cpp");
        let path_bytes = path.as_os_str().as_encoded_bytes().to_vec();
        let mut ov = Overlay::new();
        ov.create(&path, Arc::from(b"namespace legacy { void f(); void h(); }\n".as_slice()))
            .unwrap();
        let sm = SourceManager::new();
        sm.set_overlay(Arc::new(ov));
        let fid = sm.load_regular_file(&path).unwrap();
        let loc = sm.loc(fid, 0);

        let interner = Arc::new(Interner::new());
        let leg_sym = interner.intern("legacy");
        let f_sym = interner.intern("f");
        let h_sym = interner.intern("h");
        let mut ast = Ast::new(interner, TypeContext::default());
        let tu = ast.tu;
        let fn_ty = ast.types.function(
            QualType::unqual(TypeId::VOID),
            &[],
            FuncInfo::default(),
            ExcSpec::None,
        );
        let legacy_ns = AstBuilder::new(&mut ast).namespace(
            DeclHead::new(tu, DeclName::ident(leg_sym), loc),
            false,
            None,
        );
        let f_decl = AstBuilder::new(&mut ast).function(
            DeclHead::new(legacy_ns, DeclName::ident(f_sym), loc),
            DeclKind::Function,
            fn_ty,
            FnSpec::default(),
            None,
        );
        let h_decl = AstBuilder::new(&mut ast).function(
            DeclHead::new(legacy_ns, DeclName::ident(h_sym), loc),
            DeclKind::Function,
            fn_ty,
            FnSpec::default(),
            None,
        );

        let mut refs = WrittenRefs::default();
        refs.set_on(true);
        let id = refs
            .push(WrittenRef {
                range: Span::new(loc, loc),
                entity: Some(f_decl),
                found: Some(f_decl),
                enclosing: Some(h_decl),
                qualifier: RefQualifier::NONE,
                role: RefRole::Operator,
                flags: 0,
                // Kiln WP-3933 (`would-be-dep`, #1090): none in these rows.
                extra_flags: 0,
                how: RefLookup::Unqualified,
            })
            .expect("push written ref");
        let rs = refs.intern_routes(
            &[],
            &[KilnRoute {
                kind: KilnRouteKind::Ordinary {
                    scope: legacy_ns,
                    udir: None,
                    path: QualPath::EMPTY,
                },
                found: f_decl,
            }],
            ROUTES_COMPLETE,
        );
        refs.set_routes(id, rs);

        let pb = path_bytes.clone();
        let sp = move |f: FileId| if f == fid { pb.clone() } else { Vec::new() };
        let ownership = Ownership {
            owned: vec![path_bytes.clone()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        };
        let ro_files = slip_digest::ReadOnlyFiles::new(Some(&ownership), &sm, &sp);
        let input = slip_digest::Input { ast: &ast, sm: &sm, subject_path: &sp, inclusions: None };
        let mut keys = Keys::with_read_only(&input, slip_digest::ReadOnly::files(&ro_files));
        let migrate_rule = MigrateRule::parse("legacy", "legacy::sub").unwrap();
        let mut ns_cache = NsCache::new(&migrate_rule);
        assert!(
            scope_passes_bold_test(&ast, &mut ns_cache, &migrate_rule, legacy_ns),
            "precondition: legacy is a proper prefix of legacy::sub"
        );
        let mut file_cache = FileCache::new(&ownership, &sp);
        let mut ties = FriendTies::default();
        let facts = collect_from_refs(
            &ast,
            &sm,
            &refs,
            Some(&path_bytes),
            &migrate_rule,
            &mut keys,
            &mut ns_cache,
            &mut file_cache,
            &mut ties,
            false,
        )
        .expect("MR2 unit test must succeed");
        let fact =
            facts.holds.get(&path_bytes[..]).expect("hold row must NOT be dropped by bold test");
        assert_eq!(fact.rows.len(), 1);
        assert_eq!(fact.rows[0].class, HoldClass::HOp);
        assert!(matches!(fact.rows[0].holder, Some(UnitRef::Keyed(_))));
        assert_eq!(fact.rows[0].routes.len(), 1);
        assert!(
            matches!(fact.rows[0].routes[0].found, UnitRef::Keyed(_)),
            "found under --from must never resolve to Fixed: {:?}",
            fact.rows[0].routes[0]
        );
        assert_eq!(fact.rows[0].routes[0].kind, ModelRouteKind::OrdNs);
    }
}
