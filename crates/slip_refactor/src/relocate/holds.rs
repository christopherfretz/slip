//! Lookup-hold raw fact writer (`FACT_KIND_LOOKUP_HOLDS`, kind 7; `spec/migrate.md`
//! §2.2, Design 227r §2, WP-234).
//!
//! Translates Kiln's lookup-route records (`spec/ast.md` §18.16, WP-3885) across
//! entries, per-specialisation rows (`specs`), substitution rows (`subst_keys`) and
//! token-less selections (`token_less_selections`) directly into [`LookupHoldsFact`]
//! rows. Runs no lookup, follows no scope chain, reads no definition-context found
//! set, and names no function.

use std::collections::{BTreeMap, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, FriendKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{
    AdlSet, REF_BUILTIN, REF_GROUP, RefLookup, RefQualifier, RefRole, Route as KilnRoute,
    RouteKind as KilnRouteKind, RouteState, SPEC_BUILTIN, WrittenRefs,
};
use slip_kiln::kiln::source::{ExpansionKind, FileOrigin, Loc, SourceManager, Span};
use slip_model::keys::Parent;
use slip_model::migrate::{
    HoldClass, HoldRoute, HoldRow, LookupHoldsFact, MigrateRule, RouteKind as ModelRouteKind,
    UnitRef,
};
use slip_model::transform::FileClass;

use super::keyless::{Holder, holder_of, unit_holding};
use super::{FileCache, FriendTies, NsCache, unit_key_why};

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
) -> Result<BTreeMap<Vec<u8>, LookupHoldsFact>, String> {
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
) -> Result<BTreeMap<Vec<u8>, LookupHoldsFact>, String> {
    let mut params: Option<HashMap<DeclId, DeclId>> = None;
    let mut per_file: BTreeMap<Vec<u8>, Vec<HoldRow>> = BTreeMap::new();

    // 1. Main entries (`WrittenRef`).
    for (id, e) in refs.iter() {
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
        )?;
    }

    let mut out = BTreeMap::new();
    for (file, rows) in per_file {
        if rows.is_empty() {
            continue;
        }
        let fact = LookupHoldsFact::from_rows(rows)
            .map_err(|e| format!("lookup_unknown: invalid lookup_holds fact: {e}"))?;
        out.insert(file, fact);
    }
    Ok(out)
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
                // Complete, empty route set: member function or built-in (Kiln C1).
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
        classify_hold(ast, sm, keys, ns_cache, file_cache, params, ties, row, routes)?
    else {
        return Ok(());
    };

    // Design 227r §2.4: translate holder-independent routes first, checking for any
    // always-alive route that drops the entire row.
    let mut adl_routes: Vec<HoldRoute> = Vec::new();
    let mut ord_pending: Vec<(UnitRef, bool, Option<DeclId>)> = Vec::new();

    for route in routes {
        match route.kind {
            KilnRouteKind::AdlFriend { .. } => {
                // Always alive (the class is associated wherever it is, and the friend's text
                // is the class's).
                return Ok(());
            }
            KilnRouteKind::Qualified { .. } => {
                // Kiln WP-4142 qualified routes are outside Design 227r kind 7; every
                // qualified row is skipped at the top of `process_row`. Fail closed if an
                // unqualified row ever carries one (WP-269 SF).
                return Err(format!(
                    "lookup_unknown: {} carries an unexpected Qualified route outside Design \
                     227r kind 7 (`spec/migrate.md` §2.2, kind 7)",
                    row_label(ast, row),
                ));
            }
            KilnRouteKind::AdlNamespace { ns } => {
                let f =
                    resolve_found(ast, sm, keys, ns_cache, file_cache, params, ties, route.found)?;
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
                // unnamed namespace's members (Ruling #2). A chain of 2+ explicit directives
                // exceeds fact kind 7's single-directive `ord_udir` format -> fail closed
                // `lookup_unknown` (Design 227r §7 item 4b).
                let explicit_udirs: Vec<DeclId> = refs
                    .route_udirs(route)
                    .iter()
                    .copied()
                    .filter(|&d| !ast.decls.get(d).has(DeclFlags::IMPLICIT))
                    .collect();
                if explicit_udirs.len() > 1 {
                    return Err(format!(
                        "lookup_unknown: {} is reached through a {}-hop using-directive chain \
                         (kind 7 supports single-directive ord_udir only; `spec/migrate.md` \
                         §2.2, kind 7)",
                        row_label(ast, row),
                        explicit_udirs.len(),
                    ));
                }
                let eff_udir = explicit_udirs.first().copied();
                if eff_udir.is_none() && ast.decls.get(scope).kind().is_function() {
                    // Block scope: the declaration is in the holder's own text -> always alive.
                    return Ok(());
                }
                let f =
                    resolve_found(ast, sm, keys, ns_cache, file_cache, params, ties, route.found)?;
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
                ord_pending.push((f, passes_bold, eff_udir));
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

        for &(f, passes_bold, eff_udir) in &ord_pending {
            match eff_udir {
                None => {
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
                }
                Some(udir_decl) => {
                    let d = match resolve_decl_unit(
                        ast, sm, keys, ns_cache, file_cache, params, ties, udir_decl,
                    ) {
                        ResolvedUnit::Ref(u) => u,
                        ResolvedUnit::ContentKeyed(w) => {
                            if !adl_routes.is_empty() {
                                // Stricter disjunction: drop this ordinary directive route when an
                                // ADL route already exists rather than pinning the directive's root.
                                continue;
                            }
                            pin_udirs.push(w);
                            UnitRef::Pinned
                        }
                        ResolvedUnit::Text => {
                            // Rule 6: directive at `Holder::Text`.
                            return Err(format!(
                                "lookup_unknown: {} uses a using-directive held by no declaration \
                                 (`spec/migrate.md` §2.2, kind 7)",
                                row_label(ast, row),
                            ));
                        }
                    };
                    if f == UnitRef::Fixed && passes_bold {
                        // Row 6: directive stands in for the found declaration.
                        if d == h || (is_constant(d) && is_constant(h)) {
                            always_alive = true;
                            break;
                        }
                        ord_routes.push(HoldRoute { found: d, kind: ModelRouteKind::OrdNs });
                    } else {
                        // Row 7: `ord_udir(f, d, h)`.
                        if (is_constant(f) && is_constant(d) && is_constant(h))
                            || (f == d && d == h)
                        {
                            always_alive = true;
                            break;
                        }
                        ord_routes.push(HoldRoute {
                            found: f,
                            kind: ModelRouteKind::OrdUdir { directive: d },
                        });
                    }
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

/// Design 227r §2.3: returns `Some(class)` if `row` gets a hold, `None` if it is a
/// requalifier's row.
#[allow(clippy::too_many_arguments, reason = "extract caches")]
fn classify_hold(
    ast: &Ast,
    sm: &SourceManager,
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
                "lookup_unknown: using-shadow {} has no using-declaration in Kiln \
                 (`spec/migrate.md` §2.2, kind 7)",
                slip_digest::display_name(ast, found),
            )
        })?
    } else {
        found
    };
    match resolve_decl_unit(ast, sm, keys, ns_cache, file_cache, params, ties, decl) {
        ResolvedUnit::Ref(u) => Ok(u),
        ResolvedUnit::Text | ResolvedUnit::ContentKeyed(_) => Err(format!(
            "lookup_unknown: found declaration {} is held by no keyed or keyless unit \
             (`spec/migrate.md` §2.2, kind 7)",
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

    /// Helper: builds a minimal synthetic AST with `namespace legacy { void f(); }` and
    /// one `WrittenRef` entry configured by `configure`.
    fn run_hand_built_entry(
        role: RefRole,
        how: RefLookup,
        configure: impl FnOnce(&mut WrittenRefs, DeclId, DeclId, WrittenRefId),
    ) -> Result<BTreeMap<Vec<u8>, LookupHoldsFact>, String> {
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
                flags: 0,
                // Kiln WP-3933 (`would-be-dep`, #1090): none in these rows.
                extra_flags: 0,
                how,
            })
            .expect("push written ref");
        configure(&mut refs, legacy_ns, f_decl, id);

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
        )
    }

    /// Design 227r §5 mutant 13 ("2.6 rule 2 skipped | a unit test on a hand-built table"):
    /// a row with `how ∈ {Adl, Both}`, NO route set, NO ADL set, and role `Expr` (so rules
    /// 1, 3 and 4 do NOT fire) MUST fail closed with `lookup_unknown` via rule 2.
    #[test]
    fn adl_hold_rule2_how_adl_or_both_without_routes_fails_closed() {
        for how in [RefLookup::Adl, RefLookup::Both] {
            let err = run_hand_built_entry(RefRole::Expr, how, |_, _, _, _| {})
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
        let err =
            run_hand_built_entry(RefRole::Expr, RefLookup::Unqualified, |refs, _ns, _f, id| {
                let rs = refs.intern_routes(&[], &[], 0);
                refs.set_routes(id, rs);
            })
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
        let err3 =
            run_hand_built_entry(RefRole::Expr, RefLookup::Unqualified, |refs, ns, _f, id| {
                refs.set_adl(id, AdlSet::new(&[ns], &[], &[]));
            })
            .expect_err("rule 3 must fail closed");
        assert!(err3.starts_with("lookup_unknown:"), "rule 3: {err3}");

        let err4 = run_hand_built_entry(RefRole::Operator, RefLookup::Unqualified, |_, _, _, _| {})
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
            )
        };

        // Control: matching `found == f_decl` is accepted as a requalifier's row (no hold).
        let ok = run_with_found(f_decl).expect("matching found == entity must succeed");
        assert!(ok.is_empty(), "requalifier's row should produce no hold: {ok:?}");

        // F8: mismatched `found == g_decl` while `entity == f_decl` MUST fail closed.
        let err = run_with_found(g_decl).expect_err("mismatched found != entity must fail closed");
        assert!(
            err.starts_with("lookup_unknown:") && err.contains("not a declaration of entity"),
            "F8 must report lookup_unknown for mismatched found/entity: {err}"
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
        )
        .expect("MR2 unit test must succeed");
        let fact = facts.get(&path_bytes[..]).expect("hold row must NOT be dropped by bold test");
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

    /// WP-269 SF: `KilnRouteKind::Qualified` in `process_row`'s route loop MUST fail closed
    /// with `lookup_unknown:` instead of returning `Ok(())` (which would silently drop holds).
    /// Covers:
    /// - unqualified row carrying `[Qualified]` -> `lookup_unknown:`;
    /// - unqualified row carrying `[AdlNamespace, Qualified]` (keyed `found` and distinct keyed
    ///   bringer so `AdlNamespace` does not short-circuit) -> `lookup_unknown:`;
    /// - unqualified row carrying `[Ordinary, Qualified]` -> `lookup_unknown:`;
    /// - control: unqualified row carrying `[AdlFriend]` -> still `Ok` (always-alive);
    /// - control: qualified row (`qualifier != NONE`, `how = None`, `entity = None`) carrying
    ///   `[Qualified]` -> skipped by outer `row.qualified` check, returns `Ok`.
    #[test]
    #[allow(clippy::too_many_lines, reason = "hand-built synthetic AST and SourceManager fixture")]
    fn wp269_unqualified_row_with_qualified_route_fails_closed() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("synthetic_wp269_qual_route.cpp");
        let path_bytes = path.as_os_str().as_encoded_bytes().to_vec();
        let mut ov = Overlay::new();
        ov.create(&path, Arc::from(b"namespace legacy { void f(); void b(); }\n".as_slice()))
            .unwrap();
        let sm = SourceManager::new();
        sm.set_overlay(Arc::new(ov));
        let fid = sm.load_regular_file(&path).unwrap();
        let loc = sm.loc(fid, 0);

        let interner = Arc::new(Interner::new());
        let leg_sym = interner.intern("legacy");
        let f_sym = interner.intern("f");
        let b_sym = interner.intern("b");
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
        let b_decl = AstBuilder::new(&mut ast).function(
            DeclHead::new(legacy_ns, DeclName::ident(b_sym), loc),
            DeclKind::Function,
            fn_ty,
            FnSpec::default(),
            None,
        );

        let run_case = |qualifier: RefQualifier,
                        entity: Option<DeclId>,
                        how: RefLookup,
                        with_adl: bool,
                        routes: &[KilnRoute]| {
            let mut refs = WrittenRefs::default();
            refs.set_on(true);
            let id = refs
                .push(WrittenRef {
                    range: Span::new(loc, loc),
                    entity,
                    found: entity,
                    enclosing: Some(b_decl),
                    qualifier,
                    role: RefRole::Operator,
                    flags: 0,
                    extra_flags: 0,
                    how,
                })
                .expect("push written ref");
            if with_adl {
                refs.set_adl(id, AdlSet::with_bringers(&[legacy_ns], &[], &[], &[&[b_decl]]));
            }
            let rs = refs.intern_routes(&[], routes, ROUTES_COMPLETE);
            refs.set_routes(id, rs);

            let pb = path_bytes.clone();
            let sp = move |f: FileId| if f == fid { pb.clone() } else { Vec::new() };
            let ownership = Ownership {
                owned: vec![path_bytes.clone()],
                readonly: Vec::new(),
                rebuilt: Vec::new(),
            };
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
            )
        };

        let qual_route = KilnRoute {
            kind: KilnRouteKind::Qualified { ns: legacy_ns, path: QualPath::EMPTY },
            found: f_decl,
        };
        let adl_ns_route =
            KilnRoute { kind: KilnRouteKind::AdlNamespace { ns: legacy_ns }, found: f_decl };
        let ord_route = KilnRoute {
            kind: KilnRouteKind::Ordinary { scope: legacy_ns, udir: None, path: QualPath::EMPTY },
            found: f_decl,
        };
        let adl_friend_route =
            KilnRoute { kind: KilnRouteKind::AdlFriend { class: b_decl }, found: f_decl };

        // 1. Unqualified row with [Qualified] -> fails closed.
        let err = run_case(
            RefQualifier::NONE,
            Some(f_decl),
            RefLookup::Unqualified,
            false,
            &[qual_route],
        )
        .expect_err("unqualified row with Qualified route must fail closed");
        assert!(
            err.starts_with("lookup_unknown:") && err.contains("unexpected Qualified route"),
            "unexpected error for [Qualified]: {err}"
        );

        // 2. Unqualified row with [AdlNamespace, Qualified] -> fails closed (never drops ADL hold).
        let err_adl = run_case(
            RefQualifier::NONE,
            Some(f_decl),
            RefLookup::Adl,
            true,
            &[adl_ns_route, qual_route],
        )
        .expect_err("unqualified row with [AdlNamespace, Qualified] must fail closed");
        assert!(
            err_adl.starts_with("lookup_unknown:")
                && err_adl.contains("unexpected Qualified route"),
            "unexpected error for [AdlNamespace, Qualified]: {err_adl}"
        );

        // 3. Unqualified row with [Ordinary, Qualified] -> fails closed.
        let err_ord = run_case(
            RefQualifier::NONE,
            Some(f_decl),
            RefLookup::Unqualified,
            false,
            &[ord_route, qual_route],
        )
        .expect_err("unqualified row with [Ordinary, Qualified] must fail closed");
        assert!(
            err_ord.starts_with("lookup_unknown:")
                && err_ord.contains("unexpected Qualified route"),
            "unexpected error for [Ordinary, Qualified]: {err_ord}"
        );

        // 4. Control: [AdlFriend] remains always-alive (`Ok`, no hold).
        let ok_friend =
            run_case(RefQualifier::NONE, Some(f_decl), RefLookup::Adl, true, &[adl_friend_route])
                .expect("AdlFriend must remain always-alive");
        assert!(ok_friend.is_empty(), "AdlFriend should produce no hold: {ok_friend:?}");

        // 5. Control: qualified row with `how == None` and `entity == None` is skipped by
        //    `row.qualified` at the top of `process_row` (`Ok`, no hold).
        let ok_qual = run_case(RefQualifier::GLOBAL, None, RefLookup::None, false, &[qual_route])
            .expect("qualified row must be skipped by outer row.qualified guard");
        assert!(ok_qual.is_empty(), "skipped qualified row should produce no hold: {ok_qual:?}");
    }
}
