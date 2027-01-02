//! Ties to units with no unit key (WP-175 fix round 11, `spec/migrate.md` §4.4,
//! `09` §5.3 `unkeyed_unit`).
//!
//! A unit under `--from` with no unit key keeps its name (its root block is pinned by
//! its `unkeyed` entry). Text that cannot follow it by a respelling must keep its name
//! too: nothing may spell a keyless unit (`09` §6, "no spelled piece without a key"), so
//! the rule is *tie, don't respell*:
//!
//! - WJ1 ([`specialisation_ties`]): a keyless explicit or partial specialisation, or
//!   deduction guide, of a keyed primary written in another opening names the primary
//!   by its old path; the primary is recorded at the specialisation's spans, so the
//!   specialisation's root pin pins it.
//! - WJ2 ([`use_ties`]): for uses whose Kiln row has no lookup-route set (non-function
//!   names, relative qualifiers, alias ties WK2, and directives on rows without routes),
//!   ties the holder, qualifying namespace aliases under `--from` (WK2), the
//!   using-declaration, and the using-directive to the keyless unit. Uses whose row has a
//!   route set are handled by `holds.rs` (kind 7 `lookup_holds`, with `found: pinned`).
//!   A content-keyed holder (`static_assert`, a using-enum) gets an `unkeyed` entry at
//!   its own spans, and a use held by a namespace (an explicit instantiation of a
//!   function) one at the member span holding it. A use that cannot be attributed to a
//!   unit fails the extract closed.

use std::collections::{HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::{DeclId, NnsId, QualType, RawId};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::{Nns, TypeView};
use slip_kiln::kiln::ast::written_refs::{
    QualLink, REF_BUILTIN, RefLookup, RefQualifier, RefRole, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::source::Loc;
use slip_kiln::whole_sets::WholeSets as _;
use slip_kiln::written::DirectivePath;
use slip_model::Digest;
use slip_model::transform::FileClass;

use super::holder::{self, Holder, HolderCache, unit_holding};
use super::{
    AliasRedecls, FileCache, FriendTies, NsCache, deduction_guide_template,
    is_synthetic_or_invalid, namespace_scope_unit, unit_key_why,
};

/// WJ1: ties the keyed primary of every keyless explicit specialisation, partial
/// specialisation and deduction guide under `--from` to it
/// ([`FriendTies::by_keyless_unit`]): the primary is recorded at the specialisation's
/// spans (S6), so the specialisation's `unkeyed` pin pins it too, whichever opening
/// either is written in.
pub(super) fn specialisation_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    for d in ast.decls.ids() {
        let primary = if let Some((_, pi)) = ast.partial_spec_info(d) {
            pi.template
        } else if let Some((_, si)) = ast.spec_info(d)
            && si.kind == SpecKind::ExplicitSpecialization
        {
            si.template
        } else if let Some(t) = deduction_guide_template(ast, d) {
            t
        } else {
            continue;
        };
        if is_synthetic_or_invalid(ast, d) || !ns_cache.under_from(ast, d) {
            continue;
        }
        let spec = namespace_scope_unit(ast, keys, d);
        let primary = namespace_scope_unit(ast, keys, primary);
        if spec == primary || !ns_cache.under_from(ast, primary) {
            continue;
        }
        let Err(Some(cause)) = unit_key_why(ast, sm, keys, file_cache, spec) else { continue };
        let Ok(pk) = unit_key_why(ast, sm, keys, file_cache, primary) else { continue };
        out.label(ast, spec, &cause);
        out.tie(spec, pk);
    }
}

/// True iff `d` (what lookup found) is a member of a namespace: its semantic context,
/// through enumerations (an unscoped enumerator) and transparent linkage blocks, is a
/// namespace. A name found in a class, a function or a template's scope is found there
/// whatever namespace its holder ends in.
fn at_namespace_scope(ast: &Ast, d: DeclId) -> bool {
    member_namespace(ast, d).is_some()
}

/// The namespace `d` is a member of, as Kiln's associated sets name namespaces (its
/// primary context; the translation unit for the global namespace): `d`'s semantic
/// context through enumerations (an unscoped enumerator) and transparent linkage
/// blocks (via Kiln's `Ast::redecl_context`). `None` when that context is a class, a
/// function or a template's scope.
fn member_namespace(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut c = ast.decls.get(d).ctx();
    for _ in 0..64 {
        let x = ast.redecl_context(c?);
        match ast.decls.get(x).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => {
                return Some(ast.primary_context(x));
            }
            DeclKind::Enum => {
                c = ast.decls.get(x).ctx();
            }
            _ => return None,
        }
    }
    None
}

/// True iff a qualified name with qualifier `q` can find another declaration once its
/// holder is in another namespace: its outermost component is unresolved, a namespace
/// strictly inside `--from` (`in::rf`: the holder's own namespace finds `in`), or a
/// namespace alias declared under `--from`. A leading `::`, a `decltype` specifier, a
/// class, or the `--from` root itself (`legacy::rf`) finds the same thing from anywhere.
fn relative_qualifier(
    ast: &Ast,
    ns_cache: &mut NsCache<'_>,
    refs: &WrittenRefs,
    q: RefQualifier,
) -> bool {
    let mut link = q.link();
    let mut outer: Option<WrittenRefId> = None;
    for _ in 0..256 {
        match link {
            QualLink::None => break,
            QualLink::Global | QualLink::Specifier => return false,
            QualLink::Entry(id) => {
                outer = Some(id);
                link = refs.get(id).qualifier.link();
            }
        }
    }
    let Some(id) = outer else { return true };
    let Some(ent) = refs.get(id).entity else { return true };
    match ast.decls.get(ent).kind() {
        DeclKind::Namespace => ns_cache.strictly_under_from(ast, ent),
        DeclKind::NamespaceAlias => ns_cache.under_from(ast, ent),
        _ => false,
    }
}

/// One reference to resolve: a written entry, or one specialisation's row of it.
pub(super) struct Use {
    pub entry: WrittenRefId,
    pub entity: DeclId,
    found: Option<DeclId>,
    how: RefLookup,
    /// Kiln's using-directive path of the row (`spec/ast.md` §18.16.4; WP-245).
    udir: DirectivePath,
    /// True iff the Kiln row carries a lookup-route set (`spec/ast.md` §18.16).
    /// Such rows are decided by `holds.rs` (fact kind 7) instead of WJ2's holder tie
    /// only when `holds::row_held_by_routes` is true.
    has_routes: bool,
    /// True iff the Kiln row carries an ADL candidate set (`spec/ast.md` §18.16).
    has_adl: bool,
}

/// Every resolved written reference, as relocate reads it: each main-table entry with
/// an entity (not a built-in candidate) and each specialization's row, with its lookup
/// kind (the default one when Kiln left it `None`), its using-directive path, and
/// whether Kiln recorded a lookup-route set on the row.
pub(super) fn written_uses(ast: &Ast) -> impl Iterator<Item = Use> + '_ {
    let refs = &ast.written_refs;
    let entries = refs.iter().filter_map(move |(id, e)| {
        let entity = e.entity?;
        if e.flags & REF_BUILTIN != 0 {
            return None;
        }
        let how = if e.how == RefLookup::None { e.default_how() } else { e.how };
        Some(Use {
            entry: id,
            entity,
            found: e.found,
            how,
            udir: DirectivePath::from_kiln(ast.udir_path_status(id)),
            has_routes: refs.route_set_id(id).is_some(),
            has_adl: refs.adl_set_id(id).is_some(),
        })
    });
    let rows = refs.specs().filter_map(move |(_, row)| {
        let entity = row.entity?;
        let e = refs.get(row.entry);
        let how = if row.how == RefLookup::None { row.default_how(e) } else { row.how };
        Some(Use {
            entry: row.entry,
            entity,
            found: row.found,
            how,
            udir: DirectivePath::from_kiln(ast.spec_udir_path_status(row)),
            has_routes: row.routes.is_some(),
            has_adl: row.adl.is_some(),
        })
    });
    entries.chain(rows)
}

/// WJ2: ties every unit whose text uses a keyless unit by a name its holder's namespace
/// finds (unqualified or relatively qualified on rows without lookup routes); see the
/// module doc.
///
/// # Errors
///
/// `unit_unknown` when a non-route keyless use's holder or qualifying alias cannot be
/// attributed to a unit.
pub(super) fn use_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
) -> Result<(), String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let refs = &ast.written_refs;
    // Entity -> its keyless unit under `--from`, memoised.
    let mut memo: HashMap<DeclId, Option<DeclId>> = HashMap::new();
    let mut keyless_of = |keys: &mut Keys<'_>,
                          ns_cache: &mut NsCache<'_>,
                          file_cache: &mut FileCache<'_>,
                          out: &mut FriendTies,
                          ent: DeclId|
     -> Option<DeclId> {
        if let Some(&r) = memo.get(&ent) {
            return r;
        }
        let r = (|| {
            if matches!(
                ast.decls.get(ent).kind(),
                DeclKind::Namespace | DeclKind::NamespaceAlias | DeclKind::TranslationUnit
            ) || !ns_cache.under_from(ast, ent)
            {
                return None;
            }
            let r = namespace_scope_unit(ast, keys, ent);
            if !ns_cache.under_from(ast, r) {
                return None;
            }
            let Err(Some(cause)) = unit_key_why(ast, sm, keys, file_cache, r) else {
                return None;
            };
            out.label(ast, r, &cause);
            Some(r)
        })();
        memo.insert(ent, r);
        r
    };
    let mut uses: Vec<(DeclId, Use)> = Vec::new();
    for u in written_uses(ast) {
        let Some(r) = keyless_of(keys, ns_cache, file_cache, out, u.entity) else { continue };
        uses.push((r, u));
    }
    // A dependent name's definition lookup (`spec/ast.md` §18.12): each declaration it
    // found by ordinary lookup (non-route ties: non-function names, relative qualifiers).
    for &(id, s) in refs.found_rows() {
        let e = refs.get(id);
        let set = refs.whole_found_set(s).map_err(|why| {
            format!("unit_unknown: a name's definition lookup is not whole ({})", why.cause())
        })?;
        if matches!(set.how, RefLookup::Member) || e.flags & REF_BUILTIN != 0 {
            continue;
        }
        for fd in set.decls {
            let Some(r) = keyless_of(keys, ns_cache, file_cache, out, fd.decl) else { continue };
            let how = if e.qualifier == RefQualifier::NONE {
                RefLookup::Unqualified
            } else {
                RefLookup::Qualified
            };
            let found = (fd.found != fd.decl).then_some(fd.found);
            uses.push((
                r,
                Use {
                    entry: id,
                    entity: fd.decl,
                    found,
                    how,
                    udir: DirectivePath::Absent,
                    has_routes: false,
                    has_adl: false,
                },
            ));
        }
    }
    using_decl_ties(ast, sm, keys, ns_cache, file_cache, out, &mut keyless_of);
    if uses.is_empty() {
        return Ok(());
    }
    let mut params = HolderCache::default();
    let mut redecls: Option<AliasRedecls> = None;
    for (r, u) in uses {
        use_tie(ast, sm, keys, ns_cache, file_cache, &mut params, &mut redecls, out, r, &u)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments, reason = "the extract's shared caches")]
fn use_tie(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut HolderCache,
    redecls: &mut Option<AliasRedecls>,
    out: &mut FriendTies,
    r: DeclId,
    u: &Use,
) -> Result<(), String> {
    let refs = &ast.written_refs;
    let e = refs.get(u.entry);
    if matches!(
        u.how,
        RefLookup::None | RefLookup::Member | RefLookup::Injected | RefLookup::Builtin
    ) {
        return Ok(());
    }
    let found = u.found.unwrap_or(u.entity);
    if !at_namespace_scope(ast, found) {
        return Ok(());
    }
    let name = || slip_digest::display_name(ast, r);
    // WK2 (FR12): a namespace alias under `--from` anywhere in the use's qualifier
    // (`L::rf`, `legacy::L::rf`, `L::in::rf`) is a declaration the use's spelling
    // depends on: it stays with `r` whatever the holder does.
    if e.qualifier != RefQualifier::NONE {
        let redecls = redecls.get_or_insert_with(|| AliasRedecls::build(ast));
        alias_ties(ast, sm, keys, ns_cache, file_cache, params, redecls, out, r, e.qualifier)?;
    }
    // Design 227r §2.7 & WP-557: uses whose Kiln row carries a lookup-route set
    // are skipped here only when kind 7 decides them (`holds.rs`). Rows outside
    // kind 7 (qualified namespace routes, unqualified Nns/directive rows, and
    // unqualified non-function rows without ADL) keep WJ2's tie.
    //
    // Here the qualifier, the ADL set and the role decide nothing that `how` and the
    // entity do not. Of the rows that get this far, Kiln finds a qualified one by
    // `Qualified` alone (§18.7.2), and one found by `Unqualified` that has an ADL set
    // or is an operator selected a non-member function (§18.7.4, §18.13.6 of
    // `kiln/spec/ast.md`: a member operator is `Member`). They are passed so that both
    // readers ask one question; `wp557_routed_row_arguments_rest_on_kiln_records` pins
    // those records.
    if u.has_routes
        && super::holds::row_held_by_routes(
            ast,
            e.qualifier != RefQualifier::NONE,
            u.how,
            Some(e.role),
            u.has_adl,
            false,
            Some(u.entity),
        )
    {
        return Ok(());
    }
    let holder_tie = match u.how {
        RefLookup::Unqualified | RefLookup::Adl | RefLookup::Both => true,
        RefLookup::Qualified => relative_qualifier(ast, ns_cache, refs, e.qualifier),
        _ => false,
    };
    if !holder_tie {
        return Ok(());
    }
    match holder::of_ref(ast, refs, keys, params, u.entry) {
        Holder::Outside => {}
        Holder::Text => {
            if !e.range.lo.is_valid() {
                return Err(format!(
                    "unit_unknown: a use of {} (under --from, no unit key) is held by no \
                     declaration and has no location, so it cannot be tied to the unit \
                     whose text holds it (`spec/migrate.md` §4.4)",
                    name()
                ));
            }
            let (label, cause) = out.keyless_label.get(&r).cloned().unwrap_or_default();
            out.unkeyed_at.push((e.range.lo, label, use_cause(&cause)));
        }
        Holder::Unit(h) => {
            if h != r && ns_cache.under_from(ast, h) {
                tie_unit(ast, sm, keys, file_cache, out, r, h);
            }
        }
    }
    // Found through using-directives on a row without lookup routes: every directive
    // of Kiln's path must stay with it, not only the innermost link (WP-245, DU-1). A
    // path Kiln could not verify names no directive to tie: fail closed.
    if u.udir.is_fail_closed() {
        return Err(format!(
            "unit_unknown: a use of {} (under --from, no unit key) was found through a \
             using-directive path Kiln could not verify (`FailClosed`), so the directives \
             that must stay with it are unknown (`spec/migrate.md` §4.4)",
            name()
        ));
    }
    for &ud in u.udir.directives(ast) {
        if ns_cache.under_from(ast, ud) {
            let uu = namespace_scope_unit(ast, keys, ud);
            if uu != r {
                tie_unit(ast, sm, keys, file_cache, out, r, uu);
            }
        }
    }
    Ok(())
}

/// WK2 (FR12): ties to keyless unit `r` the unit of every namespace alias declared under
/// `--from` that is a component of qualifier `q` (outermost to innermost, the whole
/// chain): the alias moving would leave the tied use's spelling naming nothing. From each
/// such component it follows the alias-of-alias chain (`namespace L2 = L;`: `L` too,
/// WP-192 WA4), and ties every re-declaration of each alias on it (`namespace L = in;`
/// written twice: both, WP-192 fix round 2 WB2; Kiln chains no alias re-declarations,
/// [`AliasRedecls`]). Aliases written only as a using-directive's nominated name are
/// not tied here (the directive is, through the use's `udir`).
///
/// # Errors
///
/// `unit_unknown` for an alias held by no unit (one declared in a lambda owned by no
/// declaration).
#[allow(clippy::too_many_arguments, reason = "the extract's shared caches")]
fn alias_ties(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    params: &mut HolderCache,
    redecls: &AliasRedecls,
    out: &mut FriendTies,
    r: DeclId,
    q: RefQualifier,
) -> Result<(), String> {
    let refs = &ast.written_refs;
    let mut link = q.link();
    for _ in 0..256 {
        let QualLink::Entry(id) = link else { break };
        let c = refs.get(id);
        link = c.qualifier.link();
        let Some(ent) = c.entity else { continue };
        if ast.decls.get(ent).kind() != DeclKind::NamespaceAlias {
            continue;
        }
        // WP-192 WA4: walk the transitive alias-of-alias chain (`namespace L2 = L;`),
        // tying every alias under `--from` on the chain to keyless unit `r`.
        let mut cur_alias = ent;
        for _ in 0..256 {
            if ast.decls.get(cur_alias).kind() != DeclKind::NamespaceAlias {
                break;
            }
            for decl in redecls.all(cur_alias) {
                if !ns_cache.under_from(ast, decl) {
                    continue;
                }
                match unit_holding(ast, keys, params, decl) {
                    Holder::Unit(h) => {
                        if h != r && ns_cache.under_from(ast, h) {
                            tie_unit(ast, sm, keys, file_cache, out, r, h);
                        }
                    }
                    Holder::Outside => {}
                    Holder::Text => {
                        return Err(format!(
                            "unit_unknown: a use of {} (under --from, no unit key) is qualified by \
                             namespace alias {} under --from, which no unit holds, so the alias \
                             cannot be kept with it (`spec/migrate.md` §4.4)",
                            slip_digest::display_name(ast, r),
                            slip_digest::display_name(ast, decl)
                        ));
                    }
                }
            }
            match ast.using_target(cur_alias) {
                Some(next) if next != cur_alias => cur_alias = next,
                _ => break,
            }
        }
    }
    Ok(())
}

/// WJ2: every using-declaration (or using-enum) under `--from` at namespace scope that
/// names a keyless unit `r` is tied to it: a name found through it is found from where
/// it is written, so it stays with `r` (whatever the uses: conservative). Not from the
/// uses' `found`: Kiln's entry holds the function or variable template there when the
/// entity is its specialisation (`spec/ast.md` §18.2), so the shadow is not seen.
fn using_decl_ties(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
    keyless_of: &mut impl FnMut(
        &mut Keys<'_>,
        &mut NsCache<'_>,
        &mut FileCache<'_>,
        &mut FriendTies,
        DeclId,
    ) -> Option<DeclId>,
) {
    for u in ast.decls.ids() {
        if !matches!(ast.decls.get(u).kind(), DeclKind::Using | DeclKind::UsingEnum)
            || !at_namespace_scope(ast, u)
            || is_synthetic_or_invalid(ast, u)
            || !ns_cache.under_from(ast, u)
        {
            continue;
        }
        let targets: Vec<DeclId> = ast.using_named(u).map(|n| n.target).collect();
        for t in targets {
            let Some(r) = keyless_of(keys, ns_cache, file_cache, out, t) else { continue };
            let uu = namespace_scope_unit(ast, keys, u);
            if uu != r && ns_cache.under_from(ast, uu) {
                tie_unit(ast, sm, keys, file_cache, out, r, uu);
            }
        }
    }
}

/// WP-228: ties every owned macro-written `UsingDirective`, `NamespaceAlias`,
/// relatively-qualified `Using`, and `UsingEnum` at namespace scope under `--from` to the
/// units its target depends on, so its dependency counts whether its span is shared with
/// another macro-written declaration (`merge_macro_shared_spans`) or stands alone.
///
/// - **Namespace-targeting forms (`UsingDirective`, `NamespaceAlias`):** target a
///   namespace (handled by U1/U3 rather than R2/R7 entity requalification), so they tie
///   whenever the target namespace `N` is under `--from` — whether written relatively
///   (`inner`) or globally (`::legacy::inner`). Each holds at its span every keyed unit
///   lexically declared inside `N` (or a nested namespace of `N`) before it, plus any
///   namespace alias under `--from` named in its target or qualifier. If `N` has no keyed
///   unit declared before it (e.g. an empty `namespace inner {}` or a namespace only
///   populated later), the extract fails closed with `unit_unknown`.
/// - **Entity-targeting forms (`Using`, `UsingEnum`):** target a keyed entity. When
///   unqualified (`using enum E;`) or relatively qualified (`relative_nns`), each holds at
///   its span the unit whose text holds every target under `--from`
///   ([`holder::unit_or_closure`]: an enumeration local to a lambda is held by the
///   declaration that holds the lambda, WP-569) (plus any qualifying
///   namespace alias or type under `--from`, and if the qualifying namespace under `--from`
///   holds no such target — e.g. re-exporting an external name — that namespace's prior
///   keyed units, refusing `unit_unknown` if it has none). A globally qualified
///   `using ::from::...;` or `using enum ::from::...;` is left untied because a global
///   entity path resolves identically from `from` and `to` and votes unanimously at tier 2
///   (preserving WP-227's `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` contract).
/// - **External targets** (not under `--from`, e.g. `using namespace ::ext;`) tie nothing.
/// - **Missing or malformed Kiln records fail closed:** a `UsingDirective`,
///   `NamespaceAlias`, or `UsingEnum` with `using_target == None`, a `Using` with
///   `using_qualifier == None`, a `UsingDirective` whose name span matches no
///   `RefRole::UsingDirective` row, a `NamespaceAlias` with no `RefRole::NamespaceAlias`
///   row, a directive target or alias chain that ends at a non-`Namespace` or exceeds 256
///   hops, or a prior member of a target namespace whose `unit_key_why` fails with an
///   indeterminate cause all refuse `unit_unknown`.
///
/// # Errors
///
/// `unit_unknown` when a macro-written directive, namespace alias, or relative using-form
/// depends on a namespace under `--from` that has no keyed unit (or holds an unkeyed
/// indeterminate unit) declared before it, or when Kiln's target/qualifier/written-reference
/// record for the declaration is missing or malformed.
#[allow(clippy::too_many_lines, reason = "covers all four macro-written using/alias forms")]
pub(super) fn macro_using_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
) -> Result<(), String> {
    type NsUnitEntry = (DeclId, Result<Digest, String>);
    let ast = unit.ast();
    let sm = unit.sm();
    let refs = &ast.written_refs;

    let mut candidates: Vec<DeclId> = Vec::new();
    let mut need_udir_refs = false;
    let mut need_alias_refs = false;
    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        if !matches!(
            kind,
            DeclKind::UsingDirective
                | DeclKind::NamespaceAlias
                | DeclKind::Using
                | DeclKind::UsingEnum
        ) || is_synthetic_or_invalid(ast, d)
            || !at_namespace_scope(ast, d)
            || !ns_cache.under_from(ast, d)
        {
            continue;
        }
        let owned_macro = ast.decl_extents.rows_of(d).any(|ext| {
            (ext.full.lo.is_macro() || ext.full.hi.is_macro())
                && file_cache
                    .expansion_file(sm, ext.full.lo)
                    .is_some_and(|(_, c)| c == FileClass::Owned)
        });
        if !owned_macro {
            continue;
        }
        if kind == DeclKind::UsingDirective {
            need_udir_refs = true;
        } else if kind == DeclKind::NamespaceAlias {
            need_alias_refs = true;
        }
        candidates.push(d);
    }
    if candidates.is_empty() {
        return Ok(());
    }

    // Lazily index written_refs for UsingDirective (by `range.hi` — Kiln WP-3901, ledger
    // row 75: `RefRole::UsingDirective` rows do not yet carry `enclosing = Some(udir)`) and
    // NamespaceAlias (by `enclosing`) only when those candidate kinds are present, so normal
    // TUs pay zero.
    let mut udir_refs: HashMap<Loc, Vec<WrittenRefId>> = HashMap::new();
    let mut alias_refs: HashMap<DeclId, Vec<WrittenRefId>> = HashMap::new();
    if need_udir_refs || need_alias_refs {
        for (id, e) in refs.iter() {
            if need_udir_refs && e.role == RefRole::UsingDirective && e.range.hi.is_valid() {
                udir_refs.entry(e.range.hi).or_default().push(id);
            } else if need_alias_refs && let Some(enc) = holder::namespace_alias_of(ast, id) {
                alias_refs.entry(enc).or_default().push(id);
            }
        }
    }

    let mut entity_deps: Vec<(DeclId, DeclId)> = Vec::new();
    let mut ns_deps: Vec<(DeclId, &'static str, DeclId)> = Vec::new();
    let mut holders = HolderCache::default();

    for &d in &candidates {
        collect_macro_using_deps(
            ast,
            keys,
            ns_cache,
            &udir_refs,
            &alias_refs,
            &mut holders,
            d,
            &mut entity_deps,
            &mut ns_deps,
        )?;
    }

    for (uu, tu) in entity_deps {
        if uu == tu {
            continue;
        }
        match (
            unit_key_why(ast, sm, keys, file_cache, uu),
            unit_key_why(ast, sm, keys, file_cache, tu),
        ) {
            (_, Err(None)) => {}
            (Ok(uk), Ok(tk)) => {
                if uk != tk {
                    out.by_class.entry(uk).or_default().insert(tk);
                }
            }
            (Err(_), Ok(tk)) => out.tie(uu, tk),
            (_, Err(Some(cause))) => {
                out.label(ast, tu, &cause);
                tie_unit(ast, sm, keys, file_cache, out, tu, uu);
            }
        }
    }

    if ns_deps.is_empty() {
        return Ok(());
    }

    let needed_ns: HashSet<DeclId> = ns_deps.iter().map(|&(_, _, ns)| ns).collect();
    let mut ns_units: HashMap<DeclId, Vec<NsUnitEntry>> = HashMap::new();
    let mut matched: Vec<DeclId> = Vec::new();
    for m in ast.decls.ids() {
        let kind = ast.decls.get(m).kind();
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::LinkageSpec
                | DeclKind::Export
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::StaticAssert
                | DeclKind::EnumConstant
                | DeclKind::UsingDirective
                | DeclKind::UsingEnum
                | DeclKind::FileScopeAsm
                | DeclKind::Friend
                | DeclKind::Empty
        ) || is_synthetic_or_invalid(ast, m)
            || matches!(ast.templ_link(m).get(), Some((TemplLinkKind::Pattern, _)))
        {
            continue;
        }
        // Only declarations lexically written inside a namespace opening (through
        // transparent linkage/export blocks via `Ast::redecl_context`) actually open
        // that namespace where they sit.
        let first_ns = ast
            .decls
            .lexical_ctx(m)
            .or_else(|| ast.decls.get(m).ctx())
            .map(|c| ast.redecl_context(c))
            .filter(|&c| ast.decls.get(c).kind() == DeclKind::Namespace);
        let Some(mut cur_ns) = first_ns else { continue };
        matched.clear();
        for _ in 0..256 {
            let pns = ast.primary_context(cur_ns);
            if needed_ns.contains(&pns) {
                matched.push(pns);
            }
            let Some(p) = ast
                .decls
                .lexical_ctx(cur_ns)
                .or_else(|| ast.decls.get(cur_ns).ctx())
                .map(|c| ast.redecl_context(c))
                .filter(|&c| ast.decls.get(c).kind() == DeclKind::Namespace)
            else {
                break;
            };
            cur_ns = p;
        }
        if matched.is_empty() {
            continue;
        }
        let unit_ent = namespace_scope_unit(ast, keys, m);
        if !ns_cache.under_from(ast, unit_ent) {
            continue;
        }
        // `Err(None)` is a genuinely content-keyed / non-unit declaration (such as a
        // `Using` or `UsingShadow`); if no keyed unit exists before `d`, `tied == 0`
        // below still refuses `unit_unknown`. `Err(Some(cause))` is an indeterminate or
        // unplaced unit whose key failed to compute: record it so any directive targeting
        // this namespace after `m` fails closed (`unit_unknown`, WP-228 FR2 N-1).
        let entry = match unit_key_why(ast, sm, keys, file_cache, unit_ent) {
            Ok(key) => Ok(key),
            Err(Some(cause)) => Err(cause),
            Err(None) => continue,
        };
        for &pns in &matched {
            ns_units.entry(pns).or_default().push((m, entry.clone()));
        }
    }

    for (d, what, target_ns) in ns_deps {
        let uu = namespace_scope_unit(ast, keys, d);
        let uk = unit_key_why(ast, sm, keys, file_cache, uu).ok();
        let mut tied = 0usize;
        if let Some(units) = ns_units.get(&target_ns) {
            for (m, key_res) in units {
                // Kiln WP-3900 (ledger row 76): raw `DeclId` order is read as TU
                // declaration order until Kiln guarantees TU order or exposes an explicit
                // declaration sequence stamp.
                if m.raw() >= d.raw() {
                    continue;
                }
                let key = match key_res {
                    Ok(k) => *k,
                    Err(cause) => {
                        return Err(format!(
                            "unit_unknown: macro-written {what} under --from names namespace {}, \
                             which holds unkeyed unit {} ({cause}) declared before it \
                             (`spec/migrate.md` §2.2, kind 3)",
                            slip_digest::display_name(ast, target_ns),
                            slip_digest::display_name(ast, *m),
                        ));
                    }
                };
                tied += 1;
                match uk {
                    Some(dk) if dk != key => {
                        out.by_class.entry(dk).or_default().insert(key);
                    }
                    Some(_) => {}
                    None => out.tie(uu, key),
                }
            }
        }
        if tied == 0 {
            return Err(format!(
                "unit_unknown: macro-written {what} under --from names namespace {}, which \
                 has no keyed unit declared before it to hold its side (`spec/migrate.md` \
                 §2.2, kind 3)",
                slip_digest::display_name(ast, target_ns),
            ));
        }
    }

    Ok(())
}

/// Extracts the direct entity dependencies and target-namespace dependencies of one
/// macro-written using/alias declaration `d` under `--from`, failing closed (`unit_unknown`)
/// when Kiln's target, qualifier, or written-reference record is missing or malformed
/// (WP-228 FR1 N-1, FR2 WA-1 & N-1).
#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "per-kind dependency extraction for macro_using_ties"
)]
fn collect_macro_using_deps(
    ast: &Ast,
    keys: &Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    udir_refs: &HashMap<Loc, Vec<WrittenRefId>>,
    alias_refs: &HashMap<DeclId, Vec<WrittenRefId>>,
    holders: &mut HolderCache,
    d: DeclId,
    entity_deps: &mut Vec<(DeclId, DeclId)>,
    ns_deps: &mut Vec<(DeclId, &'static str, DeclId)>,
) -> Result<(), String> {
    let refs = &ast.written_refs;
    let uu = namespace_scope_unit(ast, keys, d);
    match ast.decls.get(d).kind() {
        DeclKind::UsingDirective => {
            let Some(target) = ast.using_target(d) else {
                return Err("unit_unknown: macro-written using-directive under --from has no \
                     nominated namespace target in Kiln (`spec/migrate.md` §2.2, kind 3)"
                    .to_owned());
            };
            // Kiln WP-3901 (ledger row 75): Kiln does not yet set `enclosing = Some(udir)`
            // on `RefRole::UsingDirective` rows, so we join by `e.range.hi == ext.name.hi`.
            // Fail closed rather than dropping alias dependencies silently when no matching
            // row exists.
            let Some(ids) = ast
                .decl_extents
                .get(d)
                .filter(|ext| ext.name.hi.is_valid())
                .and_then(|ext| udir_refs.get(&ext.name.hi))
            else {
                return Err(format!(
                    "unit_unknown: macro-written using-directive under --from naming {} \
                     has no matching written-reference row at its name span, so alias \
                     dependencies cannot be read (`spec/migrate.md` §2.2, kind 3)",
                    slip_digest::display_name(ast, target),
                ));
            };
            for &id in ids {
                let e = refs.get(id);
                if let Some(ent) = e.entity
                    && ast.decls.get(ent).kind() == DeclKind::NamespaceAlias
                {
                    push_alias_chain(ast, ns_cache, keys, uu, "using-directive", ent, entity_deps)?;
                }
                collect_qual_aliases(
                    ast,
                    ns_cache,
                    refs,
                    e.qualifier,
                    keys,
                    uu,
                    "using-directive",
                    entity_deps,
                )?;
            }
            let resolved =
                push_alias_chain(ast, ns_cache, keys, uu, "using-directive", target, entity_deps)?;
            let ns = ast.primary_context(resolved);
            if ns_cache.under_from(ast, ns) {
                ns_deps.push((d, "using-directive", ns));
            }
        }
        DeclKind::NamespaceAlias => {
            let Some(target) = ast.using_target(d) else {
                return Err(format!(
                    "unit_unknown: macro-written namespace alias {} under --from has no \
                     aliased target in Kiln (`spec/migrate.md` §2.2, kind 3)",
                    slip_digest::display_name(ast, d),
                ));
            };
            let Some(ids) = alias_refs.get(&d) else {
                return Err(format!(
                    "unit_unknown: macro-written namespace alias {} under --from has no \
                     written-reference row in Kiln, so qualifier alias dependencies cannot be \
                     read (`spec/migrate.md` §2.2, kind 3)",
                    slip_digest::display_name(ast, d),
                ));
            };
            for &id in ids {
                let e = refs.get(id);
                collect_qual_aliases(
                    ast,
                    ns_cache,
                    refs,
                    e.qualifier,
                    keys,
                    uu,
                    "namespace alias",
                    entity_deps,
                )?;
            }
            let resolved =
                push_alias_chain(ast, ns_cache, keys, uu, "namespace alias", target, entity_deps)?;
            let ns = ast.primary_context(resolved);
            if ns_cache.under_from(ast, ns) {
                ns_deps.push((d, "namespace alias", ns));
            }
        }
        DeclKind::Using => {
            let Some(nns) = ast.using_qualifier(d) else {
                return Err(format!(
                    "unit_unknown: macro-written using-declaration {} under --from has \
                     no qualifier in Kiln (`spec/migrate.md` §2.2, kind 3)",
                    slip_digest::display_name(ast, d),
                ));
            };
            collect_nns_aliases(ast, ns_cache, nns, keys, uu, "using-declaration", entity_deps)?;
            if !relative_nns(ast, ns_cache, nns) {
                return Ok(());
            }
            let qns = innermost_nns_namespace(ast, ns_cache, nns);
            let mut hit_qns = false;
            for n in ast.using_named(d) {
                let tu = holder::unit_or_closure(ast, keys, holders, n.target);
                if ns_cache.under_from(ast, tu) {
                    entity_deps.push((uu, tu));
                    if qns.is_some_and(|q| in_namespace_subtree(ast, tu, q)) {
                        hit_qns = true;
                    }
                }
            }
            if let Nns::Type { ty, .. } = ast.types.nns_view(nns)
                && let Some(td) = qual_type_decl(ast, ty)
            {
                let tu = holder::unit_or_closure(ast, keys, holders, td);
                if ns_cache.under_from(ast, tu) {
                    entity_deps.push((uu, tu));
                }
            }
            if let Some(q) = qns
                && !hit_qns
            {
                ns_deps.push((d, "using-declaration", q));
            }
        }
        DeclKind::UsingEnum => {
            let nns = ast.decl_qualifier(d);
            if let Some(n) = nns {
                collect_nns_aliases(ast, ns_cache, n, keys, uu, "using-enum", entity_deps)?;
            }
            if nns.is_some_and(|n| !relative_nns(ast, ns_cache, n)) {
                return Ok(());
            }
            let qns = nns.and_then(|n| innermost_nns_namespace(ast, ns_cache, n));
            let mut hit_qns = false;
            let Some(e) = ast.using_target(d) else {
                return Err("unit_unknown: macro-written using-enum under --from has no target \
                     enumeration in Kiln (`spec/migrate.md` §2.2, kind 3)"
                    .to_owned());
            };
            let tu = holder::unit_or_closure(ast, keys, holders, e);
            if ns_cache.under_from(ast, tu) {
                entity_deps.push((uu, tu));
                if qns.is_some_and(|q| in_namespace_subtree(ast, tu, q)) {
                    hit_qns = true;
                }
            }
            if let Some(q) = qns
                && !hit_qns
            {
                ns_deps.push((d, "using-enum", q));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Walks a `NamespaceAlias` chain starting at `start` via `ast.using_target`, pushing every
/// alias under `--from` onto `deps` as `(uu, alias_unit)`, and returns the terminal
/// `DeclKind::Namespace` (not yet primary-context normalised).
///
/// Fails closed (`unit_unknown`) if any alias link has `using_target == None`, if the chain
/// exceeds 256 hops (including a cycle), or if `start` or the chain's terminal target is not
/// a `DeclKind::Namespace` (WP-228 FR2 WA-1 & N-1).
fn push_alias_chain(
    ast: &Ast,
    ns_cache: &mut NsCache<'_>,
    keys: &Keys<'_>,
    uu: DeclId,
    what: &'static str,
    start: DeclId,
    deps: &mut Vec<(DeclId, DeclId)>,
) -> Result<DeclId, String> {
    let mut cur = start;
    for _ in 0..256 {
        if ast.decls.get(cur).kind() != DeclKind::NamespaceAlias {
            if ast.decls.get(cur).kind() != DeclKind::Namespace {
                return if cur == start {
                    Err(format!(
                        "unit_unknown: macro-written {what} under --from targets non-namespace {} \
                         (`spec/migrate.md` §2.2, kind 3)",
                        slip_digest::display_name(ast, cur),
                    ))
                } else {
                    Err(format!(
                        "unit_unknown: macro-written {what} under --from chains through alias {} \
                         to non-namespace {} (`spec/migrate.md` §2.2, kind 3)",
                        slip_digest::display_name(ast, start),
                        slip_digest::display_name(ast, cur),
                    ))
                };
            }
            return Ok(cur);
        }
        if ns_cache.under_from(ast, cur) {
            deps.push((uu, namespace_scope_unit(ast, keys, cur)));
        }
        let Some(next) = ast.using_target(cur) else {
            return Err(format!(
                "unit_unknown: macro-written {what} under --from chains through alias {} with no \
                 target in Kiln (`spec/migrate.md` §2.2, kind 3)",
                slip_digest::display_name(ast, cur),
            ));
        };
        cur = next;
    }
    Err(format!(
        "unit_unknown: macro-written {what} under --from chains through alias {} past 256 hops \
         (`spec/migrate.md` §2.2, kind 3)",
        slip_digest::display_name(ast, start),
    ))
}

/// True iff nested-name-specifier `nns` is relative to the enclosing namespace under
/// `--from` (outermost component is a namespace strictly under `--from`, a namespace alias
/// under `--from`, a type under `--from`, or unresolved; never `::` or a splice).
fn relative_nns(ast: &Ast, ns_cache: &mut NsCache<'_>, mut nns: NnsId) -> bool {
    for _ in 0..256 {
        match ast.types.nns_view(nns) {
            Nns::Global | Nns::Splice(_) => return false,
            Nns::Namespace { prefix: Some(p), .. }
            | Nns::NamespaceAlias { prefix: Some(p), .. }
            | Nns::Type { prefix: Some(p), .. }
            | Nns::Identifier { prefix: Some(p), .. } => nns = p,
            Nns::Namespace { prefix: None, ns } => {
                return ns_cache.strictly_under_from(ast, ns);
            }
            Nns::NamespaceAlias { prefix: None, alias, .. } => {
                return ns_cache.under_from(ast, alias);
            }
            Nns::Type { prefix: None, ty, .. } => {
                return qual_type_decl(ast, ty).is_some_and(|d| ns_cache.under_from(ast, d));
            }
            Nns::Identifier { prefix: None, .. } => return true,
        }
    }
    false
}

/// Declaration named by `ty` (preferring an alias/typedef as written, else its record/enum).
fn qual_type_decl(ast: &Ast, ty: QualType) -> Option<DeclId> {
    match ast.types.view(ty.ty()) {
        TypeView::Typedef { decl, .. } => Some(decl),
        TypeView::Using { shadow, .. } => Some(ast.shadow_using(shadow).unwrap_or(shadow)),
        _ => ast.types.as_record(ty).or_else(|| ast.types.as_enum(ty)),
    }
}

/// Collects every `NamespaceAlias` (and its transitive `using_target` chain) under `--from`
/// in `nns` into `deps` as `(uu, alias_unit)`.
fn collect_nns_aliases(
    ast: &Ast,
    ns_cache: &mut NsCache<'_>,
    mut nns: NnsId,
    keys: &Keys<'_>,
    uu: DeclId,
    what: &'static str,
    deps: &mut Vec<(DeclId, DeclId)>,
) -> Result<(), String> {
    for _ in 0..256 {
        match ast.types.nns_view(nns) {
            Nns::NamespaceAlias { prefix, alias, .. } => {
                push_alias_chain(ast, ns_cache, keys, uu, what, alias, deps)?;
                let Some(p) = prefix else { break };
                nns = p;
            }
            Nns::Namespace { prefix, .. }
            | Nns::Type { prefix, .. }
            | Nns::Identifier { prefix, .. } => {
                let Some(p) = prefix else { break };
                nns = p;
            }
            Nns::Global | Nns::Splice(_) => break,
        }
    }
    Ok(())
}

/// Collects every `NamespaceAlias` (and its transitive `using_target` chain) under `--from`
/// in `WrittenRefs` qualifier `q`.
#[allow(clippy::too_many_arguments, reason = "qualifier walker for collect_macro_using_deps")]
fn collect_qual_aliases(
    ast: &Ast,
    ns_cache: &mut NsCache<'_>,
    refs: &WrittenRefs,
    q: RefQualifier,
    keys: &Keys<'_>,
    uu: DeclId,
    what: &'static str,
    deps: &mut Vec<(DeclId, DeclId)>,
) -> Result<(), String> {
    let mut link = q.link();
    for _ in 0..256 {
        let QualLink::Entry(id) = link else { break };
        let c = refs.get(id);
        link = c.qualifier.link();
        if let Some(ent) = c.entity
            && ast.decls.get(ent).kind() == DeclKind::NamespaceAlias
        {
            push_alias_chain(ast, ns_cache, keys, uu, what, ent, deps)?;
        }
    }
    Ok(())
}

/// Innermost namespace under `--from` named by `nns` (if `nns` ends at a namespace or alias).
fn innermost_nns_namespace(ast: &Ast, ns_cache: &mut NsCache<'_>, nns: NnsId) -> Option<DeclId> {
    let ns = match ast.types.nns_view(nns) {
        Nns::Namespace { ns, .. } | Nns::NamespaceAlias { ns, .. } => {
            ast.primary_context(ast.resolve_alias(ns))
        }
        _ => return None,
    };
    (ast.decls.get(ns).kind() == DeclKind::Namespace && ns_cache.under_from(ast, ns)).then_some(ns)
}

/// True iff declaration `d`'s enclosing namespace chain contains primary namespace `ns`.
fn in_namespace_subtree(ast: &Ast, d: DeclId, ns: DeclId) -> bool {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..256 {
        let Some(c) = cur else { return false };
        match ast.decls.get(c).kind() {
            DeclKind::Namespace => {
                if ast.primary_context(c) == ns {
                    return true;
                }
            }
            DeclKind::TranslationUnit => return false,
            _ => {}
        }
        cur = ast.decls.get(c).ctx();
    }
    false
}

/// The `unkeyed` cause of a unit that stays because it uses keyless unit `cause`'s unit.
fn use_cause(cause: &str) -> String {
    format!("uses a unit with no unit key ({cause}) by a name only its namespace finds")
}

/// Ties unit `h` to keyless unit `r`: a keyed `h` is recorded at `r`'s spans; a
/// content-keyed one gets an `unkeyed` entry at its own; a keyless one pins itself.
fn tie_unit(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
    r: DeclId,
    h: DeclId,
) {
    match unit_key_why(ast, sm, keys, file_cache, h) {
        Ok(hk) => out.tie(r, hk),
        Err(Some(_)) => {}
        Err(None) => {
            let (n, c) = out.keyless_label.get(&r).cloned().unwrap_or_default();
            out.unkeyed_by_text.entry(h).or_default().insert((n, use_cause(&c)));
        }
    }
}

/// A location's use in [`FriendTies::unkeyed_at`].
pub(super) type TextUse = (Loc, String, String);

#[cfg(test)]
mod tests {
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::ast::written_refs::{AdlSet, RefRole, SPEC_BUILTIN};
    use slip_kiln::tree::Tree;

    use super::*;

    /// Parses `src` as `main.cpp` (C++20, written references kept) and runs `f` on its
    /// AST.
    fn with_ast<R: Send>(tag: &str, src: &str, f: impl FnOnce(&Ast) -> R + Send) -> R {
        let exe = std::env::current_exe().unwrap();
        let tree = Tree::new(exe.parent().unwrap(), tag, &[("main.cpp", src.as_bytes())]).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let mut o = ParseOptions::default();
        o.written = true;
        let (_, got) = tree
            .parse(&obs, &o, |unit| {
                assert_eq!(unit.errors(), 0, "{tag}: parse errors");
                f(unit.ast())
            })
            .unwrap();
        got.unwrap()
    }

    type Names = Option<(Vec<String>, Vec<String>)>;

    /// An associated set by name: namespaces, then classes and enumerations, each
    /// sorted (the global namespace is `::`).
    fn set_names(ast: &Ast, set: Option<&AdlSet>) -> Names {
        let name = |d: DeclId| {
            if ast.decls.get(d).kind() == DeclKind::TranslationUnit {
                "::".to_owned()
            } else {
                slip_digest::display_name(ast, d)
            }
        };
        set.map(|set| {
            let mut ns: Vec<String> = set.namespaces().iter().map(|&d| name(d)).collect();
            let mut cls: Vec<String> =
                set.classes().iter().chain(set.enums()).map(|&d| name(d)).collect();
            ns.sort();
            cls.sort();
            (ns, cls)
        })
    }

    /// The recorded associated set of each use of `callee` across entries and
    /// per-specialisation rows; `None` for a use with no set.
    fn adl_sets(tag: &str, src: &str, callee: &str) -> Vec<Names> {
        let got = with_ast(tag, src, |ast| {
            let refs = &ast.written_refs;
            let matches_callee = |ent: DeclId| {
                let n = slip_digest::display_name(ast, ent);
                n == callee || n.starts_with(&format!("{callee}("))
            };
            let entries = refs.iter().filter_map(|(id, e)| {
                let ent = e.entity?;
                if e.flags & REF_BUILTIN != 0 || !matches_callee(ent) {
                    return None;
                }
                Some(set_names(ast, refs.whole_adl_set(id).map(Result::unwrap)))
            });
            let specs = refs.specs().filter_map(|(_, row)| {
                let ent = row.entity?;
                if !matches_callee(ent) {
                    return None;
                }
                Some(set_names(ast, refs.whole_spec_adl_set(row).map(Result::unwrap)))
            });
            entries.chain(specs).collect::<Vec<Names>>()
        });
        assert!(!got.is_empty(), "{tag}: no use of {callee}");
        got
    }

    fn set_of(ns: &[&str], cls: &[&str]) -> (Vec<String>, Vec<String>) {
        let v = |x: &[&str]| x.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        (v(ns), v(cls))
    }

    // The four Kiln ADL set defects of WP-191 (K1, K2, K3, K5), fixed in Kiln
    // 1.4.0 RC `76435783a`. Each asserts the set clang's lookup uses
    // ([basic.lookup.argdep]/3) on the row relocate reads. clang++-19 accepts each
    // source and resolves the call to the operator named.

    /// K1 (Kiln WP-3789): the specialization's `==` takes its set from the
    /// operands as written (`n1::D1`), not as converted to the parameter type `B`.
    #[test]
    fn adl_set_k1_operands_unconverted() {
        let got = adl_sets(
            "wp217-k1",
            "struct B {}; bool operator==(B, B) { return true; }\n\
             namespace n1 { struct D1 : B {}; }\n\
             template <class T> bool pe(T a, T b) { return a == b; }\n\
             bool x = pe(n1::D1{}, n1::D1{});\n",
            "operator==",
        );
        assert!(got.contains(&Some(set_of(&["::", "n1"], &["B", "n1::D1"]))), "{got:?}");
    }

    /// K2 (Kiln WP-3790): in `co<int>`, `co_await t` through `await_transform` to
    /// `x::X`, which has no `operator co_await`, is the built-in `co_await` (no
    /// entity, so no `written_uses` row); its operator lookup still ran on `x::X`, so
    /// its specialization row carries `{x}/{x::X}` (WP-191 W3). Before Kiln WP-3790
    /// (pins up to `fba458ceb`) the row was `SPEC_BUILTIN` with no set; at the pin
    /// `76435783a` it carries the set, so adding `x::operator co_await` or moving
    /// `X` is a change relocate can see.
    #[test]
    fn adl_set_k2_co_await_through_await_transform() {
        let got = with_ast(
            "wp217-k2",
            "namespace std {\n\
             template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };\n\
             template <class P = void> struct coroutine_handle;\n\
             template <> struct coroutine_handle<void> {\n\
               static coroutine_handle from_address(void *) noexcept { return {}; }\n\
               void *address() const noexcept { return nullptr; }\n\
             };\n\
             template <class P> struct coroutine_handle : coroutine_handle<> {\n\
               static coroutine_handle from_address(void *) noexcept { return {}; }\n\
             };\n\
             struct suspend_never {\n\
               bool await_ready() const noexcept { return true; }\n\
               void await_suspend(coroutine_handle<>) const noexcept {}\n\
               void await_resume() const noexcept {}\n\
             };\n\
             }\n\
             namespace x {\n\
             struct X { bool await_ready() { return true; } void await_suspend(std::coroutine_handle<>) {} int await_resume() { return 1; } };\n\
             }\n\
             struct Task {\n\
               struct promise_type {\n\
                 Task get_return_object() { return {}; }\n\
                 std::suspend_never initial_suspend() { return {}; }\n\
                 std::suspend_never final_suspend() noexcept { return {}; }\n\
                 void return_void() {}\n\
                 void unhandled_exception() {}\n\
                 x::X await_transform(int) { return {}; }\n\
               };\n\
             };\n\
             template <class T> Task co(T t) { co_await t; }\n\
             Task r = co(0);\n",
            |ast| {
                let refs = &ast.written_refs;
                let op = |id: WrittenRefId| refs.get(id).role == RefRole::Operator;
                let main = refs
                    .iter()
                    .filter(|&(id, e)| op(id) && (e.entity.is_none() || e.flags & REF_BUILTIN != 0))
                    .map(|(id, _)| set_names(ast, refs.whole_adl_set(id).map(Result::unwrap)));
                let spec = refs
                    .specs()
                    .filter(|(_, r)| {
                        op(r.entry) && (r.entity.is_none() || r.flags & SPEC_BUILTIN != 0)
                    })
                    .map(|(_, r)| set_names(ast, refs.whole_spec_adl_set(r).map(Result::unwrap)));
                main.chain(spec).collect::<Vec<Names>>()
            },
        );
        assert!(got.contains(&Some(set_of(&["x"], &["x::X"]))), "{got:?}");
    }

    /// K3 (Kiln WP-3791): a member `operator==` chosen at the specialization still
    /// carries the non-member candidates' set, `{n}/{n::S}`.
    #[test]
    fn adl_set_k3_member_operator_row() {
        let got = adl_sets(
            "wp217-k3",
            "namespace n { struct S { bool operator==(const S&) const { return true; } }; }\n\
             template <class T> bool pe(T a, T b) { return a == b; }\n\
             bool x = pe(n::S{}, n::S{});\n",
            "n::S::operator==",
        );
        assert!(got.contains(&Some(set_of(&["n"], &["n::S"]))), "{got:?}");
    }

    /// K5 (Kiln WP-3794): the `==` in a dependent `explicit(bool)` is looked up at
    /// the specialization with the set of `n::V`.
    #[test]
    fn adl_set_k5_explicit_bool() {
        let got = adl_sets(
            "wp217-k5",
            "namespace n { struct V {}; constexpr bool operator==(V, V) { return false; } }\n\
             template <class T> struct S { template <class U> explicit(U{} == T{}) S(U) {} };\n\
             S<n::V> s = n::V{};\n",
            "n::operator==",
        );
        assert!(got.contains(&Some(set_of(&["n"], &["n::V"]))), "{got:?}");
    }

    /// WP-230: `member_namespace` steps through transparent linkage specifications via
    /// Kiln's `Ast::redecl_context` and `Ast::primary_context`. With `rf` inside
    /// `extern "C++"` inside `legacy`, `member_namespace(rf)` reaches `legacy`.
    #[test]
    fn wp230_keyless_member_namespace_through_extern_c() {
        let ns_name = with_ast(
            "wp230-keyless-extern-c",
            "namespace legacy {\n\
               extern \"C++\" { int rf(int) { return 1; } }\n\
             }\n",
            |ast| {
                let rf = ast
                    .decls
                    .ids()
                    .find(|&d| slip_digest::display_name(ast, d).starts_with("legacy::rf"))
                    .expect("rf");
                let ns = member_namespace(ast, rf).expect("member_namespace(rf)");
                slip_digest::display_name(ast, ns)
            },
        );
        assert_eq!(ns_name, "legacy");
    }

    /// WP-228 FR1 & FR2 N-1: missing or malformed Kiln records on a macro-written
    /// using-directive, namespace alias, using-declaration, or using-enum fail closed
    /// (`unit_unknown`) rather than skipping silently — covering `using_target == None`,
    /// `using_qualifier == None`, a missing `RefRole::NamespaceAlias` row, an unmatched
    /// `RefRole::UsingDirective` location join, a non-`Namespace` directive target, and an
    /// alias chain that breaks, ends at a non-`Namespace`, or exceeds 256 hops.
    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "tests all N-1 fail-closed Kiln-record guards together"
    )]
    fn macro_using_missing_kiln_records_fail_closed() {
        use std::sync::Arc;

        use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
        use slip_kiln::kiln::ast::decl::{DeclFlags, DeclMisc, NewDecl, Payload};
        use slip_kiln::kiln::ast::decl_extents::DeclExtent;
        use slip_kiln::kiln::ast::names::DeclName;
        use slip_kiln::kiln::ast::types::TypeContext;
        use slip_kiln::kiln::source::symbol::Interner;
        use slip_kiln::kiln::source::{SourceManager, Span};
        use slip_model::migrate::MigrateRule;

        let rule = MigrateRule::parse("legacy", "acme").unwrap();

        // Part 1: synthetic AST exercising every missing/malformed Kiln record guard in
        // `collect_macro_using_deps` and `push_alias_chain`.
        let interner = Arc::new(Interner::new());
        let leg_sym = interner.intern("legacy");
        let rec_sym = interner.intern("NotANs");
        let al1_sym = interner.intern("al1");
        let al2_sym = interner.intern("al2");
        let al3_sym = interner.intern("al3");
        let al4_sym = interner.intern("al4");
        let hop_sym = interner.intern("al_hop");
        let deep_root_sym = interner.intern("al_deep_root");
        let u_sym = interner.intern("I");
        let mut ast = Ast::new(interner, TypeContext::default());
        ast.decl_extents.set_on(true);
        let tu = ast.tu;
        let legacy_ns = AstBuilder::new(&mut ast).namespace(
            DeclHead::new(tu, DeclName::ident(leg_sym), Loc::INVALID),
            false,
            None,
        );
        let mk = |ast: &mut Ast, kind: DeclKind, name: DeclName, data: u32| {
            ast.decls.push(
                NewDecl {
                    kind,
                    flags: DeclFlags::empty(),
                    misc: DeclMisc::default(),
                    name,
                    ctx: Some(legacy_ns),
                    loc: Loc::INVALID,
                    ty: None,
                },
                Payload::None(data),
            )
        };
        let not_a_ns = mk(&mut ast, DeclKind::Empty, DeclName::ident(rec_sym), 0);
        let udir_no_target = mk(&mut ast, DeclKind::UsingDirective, DeclName::EMPTY, 0);
        let udir_non_ns = mk(&mut ast, DeclKind::UsingDirective, DeclName::EMPTY, not_a_ns.raw());
        let udir_loc = Loc::from_raw(1);
        ast.decl_extents.set(
            udir_non_ns,
            DeclExtent { name: Span::new(udir_loc, udir_loc), ..DeclExtent::default() },
        );
        let alias_no_target = mk(&mut ast, DeclKind::NamespaceAlias, DeclName::ident(al1_sym), 0);
        let alias_no_ref =
            mk(&mut ast, DeclKind::NamespaceAlias, DeclName::ident(al2_sym), legacy_ns.raw());
        let alias_broken_chain =
            mk(&mut ast, DeclKind::NamespaceAlias, DeclName::ident(al3_sym), alias_no_target.raw());
        let alias_non_ns_chain =
            mk(&mut ast, DeclKind::NamespaceAlias, DeclName::ident(al4_sym), not_a_ns.raw());
        // 257-hop alias chain (`> 256` hops -> fails closed `unit_unknown`).
        let mut al_deep = legacy_ns;
        for _ in 0..257 {
            al_deep =
                mk(&mut ast, DeclKind::NamespaceAlias, DeclName::ident(hop_sym), al_deep.raw());
        }
        let al_cyc_a =
            mk(&mut ast, DeclKind::NamespaceAlias, DeclName::ident(deep_root_sym), al_deep.raw());
        let using_no_qual = mk(&mut ast, DeclKind::Using, DeclName::ident(u_sym), 0);
        let uenum_no_target = mk(&mut ast, DeclKind::UsingEnum, DeclName::EMPTY, 0);

        let sm = SourceManager::new();
        let subject_path = |_: slip_kiln::kiln::source::FileId| Vec::new();
        let input = slip_digest::Input {
            ast: &ast,
            sm: &sm,
            subject_path: &subject_path,
            inclusions: None,
        };
        let keys = Keys::new(&input);
        let mut ns_cache = NsCache::new(&rule);
        let mut udir_refs = HashMap::new();
        udir_refs.insert(udir_loc, Vec::new());
        let mut alias_refs = HashMap::new();
        alias_refs.insert(alias_broken_chain, Vec::new());
        alias_refs.insert(alias_non_ns_chain, Vec::new());
        alias_refs.insert(al_cyc_a, Vec::new());

        for (label, decl, expect_substr) in [
            ("udir_no_target", udir_no_target, "no nominated namespace target"),
            ("udir_non_ns", udir_non_ns, "targets non-namespace"),
            ("alias_no_target", alias_no_target, "no aliased target"),
            ("alias_no_ref", alias_no_ref, "no written-reference row"),
            ("alias_broken_chain", alias_broken_chain, "chains through alias"),
            ("alias_non_ns_chain", alias_non_ns_chain, "targets non-namespace"),
            ("alias_cycle_over_256", al_cyc_a, "past 256 hops"),
            ("using_no_qual", using_no_qual, "no qualifier"),
            ("uenum_no_target", uenum_no_target, "no target enumeration"),
        ] {
            let mut entity_deps = Vec::new();
            let mut ns_deps = Vec::new();
            let err = collect_macro_using_deps(
                &ast,
                &keys,
                &mut ns_cache,
                &udir_refs,
                &alias_refs,
                &mut HolderCache::default(),
                decl,
                &mut entity_deps,
                &mut ns_deps,
            )
            .expect_err(label);
            assert!(
                err.starts_with("unit_unknown:") && err.contains(expect_substr),
                "{label}: unexpected error: {err}"
            );
        }

        // Also test a 2-hop alias chain ending at a non-`Namespace` (`al_hop -> alias_non_ns_chain -> NotANs`).
        let mut entity_deps = Vec::new();
        let err = push_alias_chain(
            &ast,
            &mut ns_cache,
            &keys,
            alias_non_ns_chain,
            "using-directive",
            alias_non_ns_chain,
            &mut entity_deps,
        )
        .expect_err("alias chain ending at non-namespace must fail closed");
        assert!(
            err.starts_with("unit_unknown:") && err.contains("to non-namespace"),
            "alias chain non-ns: {err}"
        );

        // Part 2: real parsed macro-written `using namespace inner;` and
        // `namespace al = inner;` with empty `udir_refs` / `alias_refs` maps (simulating
        // an unmatched `e.range.hi == ext.name.hi` join and a missing `RefRole::NamespaceAlias`
        // row).
        let src = "namespace legacy {\nnamespace inner { struct I { int i; }; }\n\
                   #define M(n) using namespace inner; namespace al = inner; struct n { int v; }\n\
                   M(A);\n}\n";
        let exe = std::env::current_exe().unwrap();
        let tree =
            Tree::new(exe.parent().unwrap(), "wp228-fr1-n1-join", &[("main.cpp", src.as_bytes())])
                .unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let mut o = ParseOptions::default();
        o.written = true;
        let (_, errs) = tree
            .parse(&obs, &o, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let sm = unit.sm();
                let udir = ast
                    .decls
                    .ids()
                    .find(|&d| ast.decls.get(d).kind() == DeclKind::UsingDirective)
                    .expect("parsed UsingDirective");
                let alias = ast
                    .decls
                    .ids()
                    .find(|&d| ast.decls.get(d).kind() == DeclKind::NamespaceAlias)
                    .expect("parsed NamespaceAlias");
                let sp = |_: slip_kiln::kiln::source::FileId| Vec::new();
                let inp = slip_digest::Input { ast, sm, subject_path: &sp, inclusions: None };
                let keys = Keys::new(&inp);
                let mut ns_cache = NsCache::new(&rule);
                let mut entity_deps = Vec::new();
                let mut ns_deps = Vec::new();
                let udir_err = collect_macro_using_deps(
                    ast,
                    &keys,
                    &mut ns_cache,
                    &HashMap::new(),
                    &HashMap::new(),
                    &mut HolderCache::default(),
                    udir,
                    &mut entity_deps,
                    &mut ns_deps,
                )
                .expect_err("unmatched udir_refs join must fail closed");
                let alias_err = collect_macro_using_deps(
                    ast,
                    &keys,
                    &mut ns_cache,
                    &HashMap::new(),
                    &HashMap::new(),
                    &mut HolderCache::default(),
                    alias,
                    &mut entity_deps,
                    &mut ns_deps,
                )
                .expect_err("missing alias_refs row must fail closed");
                (udir_err, alias_err)
            })
            .unwrap();
        let (udir_err, alias_err) = errs.unwrap();
        assert!(
            udir_err.starts_with("unit_unknown:")
                && udir_err.contains("no matching written-reference row"),
            "unmatched udir join: {udir_err}"
        );
        assert!(
            alias_err.starts_with("unit_unknown:")
                && alias_err.contains("no written-reference row"),
            "missing alias_refs row: {alias_err}"
        );
    }

    /// The kind-7 hold rows `holds.rs` makes of `src` (`main.cpp`, C++20, `legacy` =>
    /// `acme`) and the ties WJ2 makes of it, after `check` has read its AST.
    fn holds_and_wj2_ties(tag: &str, src: &str, check: impl FnOnce(&Ast) + Send) -> (usize, usize) {
        use slip_model::migrate::{FACT_KIND_LOOKUP_HOLDS, MigrateRule};
        use slip_model::transform::Ownership;
        use std::collections::BTreeSet;

        let exe = std::env::current_exe().unwrap();
        let tree = Tree::new(exe.parent().unwrap(), tag, &[("main.cpp", src.as_bytes())]).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let mut o = ParseOptions::default();
        o.written = true;
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let (_, got) = tree
            .parse(&obs, &o, |unit| {
                assert_eq!(unit.errors(), 0, "{tag}: parse errors");
                let ast = unit.ast();
                check(ast);
                let sp = |f: slip_kiln::kiln::source::FileId| {
                    unit.real_path(f).unwrap_or_default().to_vec()
                };
                let inp =
                    slip_digest::Input { ast, sm: unit.sm(), subject_path: &sp, inclusions: None };
                let mut keys = Keys::new(&inp);
                let mut ns_cache = NsCache::new(&rule);
                let owned: Vec<Vec<u8>> = vec![tree.root().as_os_str().as_encoded_bytes().to_vec()];
                let ownership = Ownership { owned, readonly: vec![] };
                let mut file_cache = FileCache::new(&ownership, &sp);
                let mut hold_ties = FriendTies::default();
                let facts = super::super::holds::collect(
                    unit,
                    &rule,
                    false,
                    &mut keys,
                    &mut ns_cache,
                    &mut file_cache,
                    &mut hold_ties,
                )
                .unwrap();
                let holds =
                    facts.into_rows().filter(|(_, row)| row.kind == FACT_KIND_LOOKUP_HOLDS).count();
                let mut wj2 = FriendTies::default();
                use_ties(unit, &mut keys, &mut ns_cache, &mut file_cache, &mut wj2).unwrap();
                (holds, wj2.by_keyless_unit.values().map(BTreeSet::len).sum())
            })
            .unwrap();
        got.unwrap()
    }

    /// Whether `src`'s table has a routed unqualified row of role `role`.
    fn routed_unqualified(ast: &Ast, role: RefRole) -> bool {
        let refs = &ast.written_refs;
        refs.iter().any(|(id, e)| {
            e.qualifier == RefQualifier::NONE && e.role == role && refs.route_set_id(id).is_some()
        })
    }

    #[test]
    fn wp557_unqualified_nns_and_type_with_routes_keep_wj2_tie() {
        let src = r"
namespace legacy {
template <class T> requires ([] { return true; }()) struct C { using Inner = int; };
struct NnsUser { C<int>::Inner v; };
struct TypeUser { C<int> c; };
}
";
        let (holds, tied) = holds_and_wj2_ties("wp557-nns-type", src, |ast| {
            assert!(
                routed_unqualified(ast, RefRole::Nns),
                "WP-5497 must record routes on unqualified Nns row"
            );
            assert!(
                routed_unqualified(ast, RefRole::Template),
                "WP-5497 must record routes on unqualified Template row"
            );
        });
        assert_eq!(holds, 0, "holds.rs must skip unqualified non-function Nns/Type rows");
        assert_eq!(tied, 2, "both NnsUser and TypeUser must be WJ2-tied to keyless C");
    }

    /// Kiln records a route set on a type found through a written using-directive since
    /// its WP-4536; such a use was neither held nor tied until the two readers shared
    /// `holds::row_held_by_routes`.
    #[test]
    fn wp557_type_found_through_a_using_directive_keeps_wj2_tie() {
        let src = r"
namespace legacy {
namespace in {
template <class T> requires ([] { return true; }()) struct C { int v = 0; };
}
using namespace in;
struct TypeUser { C<int> c; };
}
";
        let (holds, tied) = holds_and_wj2_ties("wp557-udir", src, |ast| {
            let refs = &ast.written_refs;
            assert!(
                refs.iter().any(|(id, e)| e.qualifier == RefQualifier::NONE
                    && e.role == RefRole::Template
                    && refs.routes(id).iter().any(|r| !refs.route_udirs(r).is_empty())),
                "C's row must carry a route through the using-directive"
            );
        });
        assert_eq!(holds, 0, "a type is outside kind 7");
        assert_eq!(tied, 1, "TypeUser must be WJ2-tied to keyless C");
    }

    #[test]
    fn wp557_unqualified_non_member_function_with_routes_is_held_and_skips_wj2() {
        let src = r"
namespace legacy {
template <class T> requires ([] { return true; }()) int rf(T x) { return x; }
int caller() { return rf(1); }
}
";
        let (holds, tied) = holds_and_wj2_ties("wp557-fn", src, |_| {});
        assert!(holds > 0, "holds.rs must hold unqualified non-member function call rf(1)");
        assert_eq!(tied, 0, "WJ2 must skip unqualified non-member function rows held by holds.rs");
    }

    /// Each routed family is decided by exactly one reader: a relatively qualified use by
    /// WJ2, a call found by argument-dependent lookup and an operator by kind 7.
    #[test]
    fn wp557_qualified_adl_and_operator_rows_have_one_reader() {
        let keyless = "template <class T> requires ([] { return true; }())";
        let routed_how = |ast: &Ast, role: RefRole, hows: &[RefLookup]| {
            written_uses(ast).any(|u| {
                u.has_routes && hows.contains(&u.how) && ast.written_refs.get(u.entry).role == role
            })
        };

        let src = format!(
            "namespace legacy {{\nnamespace in {{ {keyless} struct C {{ int v = 0; }}; }}\n\
             struct User {{ in::C<int> c; }};\n}}\n"
        );
        let (holds, tied) = holds_and_wj2_ties("wp557-qualified", &src, |ast| {
            assert!(routed_how(ast, RefRole::Template, &[RefLookup::Qualified]));
        });
        assert_eq!((holds, tied), (0, 1), "in::C<int>: WJ2 alone");

        let src = format!(
            "namespace legacy {{\nstruct A {{}};\n{keyless} int rf(T) {{ return 0; }}\n\
             int caller() {{ return rf(A{{}}); }}\n}}\n"
        );
        let (holds, tied) = holds_and_wj2_ties("wp557-adl", &src, |ast| {
            assert!(routed_how(ast, RefRole::Expr, &[RefLookup::Adl, RefLookup::Both]));
        });
        assert!(holds > 0, "rf(A{{}}): kind 7 holds it");
        assert_eq!(tied, 0, "rf(A{{}}): not WJ2's");

        let src = format!(
            "namespace legacy {{\nstruct A {{}};\n{keyless} int operator+(A, T) {{ return 0; }}\n\
             int caller() {{ return A{{}} + 1; }}\n}}\n"
        );
        let (holds, tied) = holds_and_wj2_ties("wp557-operator", &src, |ast| {
            assert!(routed_how(ast, RefRole::Operator, &[RefLookup::Adl, RefLookup::Both]));
        });
        assert!(holds > 0, "A{{}} + 1: kind 7 holds it");
        assert_eq!(tied, 0, "A{{}} + 1: not WJ2's");

        // The operand's namespace is another one, so ordinary lookup alone finds it.
        let src = format!(
            "namespace other {{ struct A {{}}; }}\nnamespace legacy {{\n\
             {keyless} int operator-(other::A, T) {{ return 0; }}\n\
             int caller() {{ return other::A{{}} - 1; }}\n}}\n"
        );
        let (holds, tied) = holds_and_wj2_ties("wp557-operator-ordinary", &src, |ast| {
            assert!(routed_how(ast, RefRole::Operator, &[RefLookup::Unqualified]));
        });
        assert!(holds > 0, "other::A{{}} - 1: kind 7 holds it");
        assert_eq!(tied, 0, "other::A{{}} - 1: not WJ2's");
    }

    /// The Kiln records by which three arguments of `use_tie`'s
    /// `holds::row_held_by_routes` call decide nothing (see the comment there), on every
    /// written use of either table: a qualified name is found by `Qualified` or
    /// `Member`; an ADL set beside `Unqualified` is a non-member function's; and an
    /// operator that is not a non-member function is `Member`.
    #[test]
    fn wp557_routed_row_arguments_rest_on_kiln_records() {
        let mixed = r#"
namespace legacy {
namespace in {
struct A { int v = 0; };
int f(A);
template <class T> int g(T);
int operator+(A, int);
int operator""_x(unsigned long long);
}
namespace alias = in;
using namespace in;
int h(int);
struct M { M operator+(M) const; int operator()(in::A) const; int m(in::A); int k() { return m({}); } };
extern M obj;
template <class T> int dep(T t) { return in::f(t) + f(t) + g(t) + (t + 1) + h(t.v); }
int call(in::A a, M m) {
  (void)(m + m);
  return in::f(a) + legacy::alias::g(a) + ::legacy::in::f(a) + f(a) + g<in::A>(a) + (a + 1)
       + operator+(a, 1) + in::operator+(a, 1) + 1_x + obj(a) + m.M::m(a) + h(1) + dep(a);
}
}
"#;
        let operators = r"
namespace other { struct A { int v = 0; }; enum class E { x }; }
namespace legacy {
int operator-(other::A, int);
other::E operator|(other::E, other::E);
template <class T> bool operator<(T, other::A);
struct M {
  int v = 0;
  M &operator=(int);
  M &operator++();
  M *operator->();
  int operator[](int) const;
  operator int() const;
  bool operator==(const M &) const;
  template <class T> M &operator<<(T);
  friend int operator*(M, M) { return 0; }
};
template <class T> int dep(T t) { return (other::A{} - 1) + (t - 1) + (t < other::A{}); }
int call(M m, other::A a) {
  m = 1;
  ++m;
  m << 1 << a;
  (void)(other::E::x | other::E::x);
  return m->v + m[0] + int(m) + (m == m) + (m != m) + m * m + (a - 1) + (m < a) + dep(a);
}
}
";
        for (tag, src) in [("wp557-records", mixed), ("wp557-records-operators", operators)] {
            with_ast(tag, src, |ast| {
                let refs = &ast.written_refs;
                let non_member = |d| super::super::holds::is_non_member_function(ast, d);
                let (mut qualified, mut adl, mut free_oper, mut member_oper) = (0, 0, 0, 0);
                let mut ordinary_oper = 0;
                for u in written_uses(ast) {
                    let e = refs.get(u.entry);
                    let at =
                        format!("{:?} {:?} {:?}", e.role, u.how, ast.decls.get(u.entity).kind());
                    if e.qualifier != RefQualifier::NONE {
                        qualified += 1;
                        assert!(matches!(u.how, RefLookup::Qualified | RefLookup::Member), "{at}");
                    }
                    if u.has_adl && u.how == RefLookup::Unqualified {
                        adl += 1;
                        assert!(non_member(u.entity), "{at}");
                    }
                    if matches!(e.role, RefRole::Operator | RefRole::UdSuffix) {
                        if non_member(u.entity) {
                            free_oper += 1;
                            ordinary_oper += usize::from(u.how == RefLookup::Unqualified);
                        } else {
                            member_oper += 1;
                            assert_eq!(u.how, RefLookup::Member, "{at}");
                        }
                    }
                }
                assert!(
                    qualified > 0 && adl > 0 && free_oper > 0 && member_oper > 0,
                    "{tag}: every family is written: {qualified} {adl} {free_oper} {member_oper}"
                );
                assert!(tag != "wp557-records-operators" || (ordinary_oper > 1 && member_oper > 5));
            });
        }
    }
}
