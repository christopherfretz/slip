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
//! - WJ2 ([`use_ties`]): every unit holding an unqualified, ADL-found or relatively
//!   qualified reference to a keyless unit, found in a namespace, is tied to it (it
//!   stays with it); so are the associated classes and enumerations through which ADL
//!   found it (those bringing a namespace of Kiln's associated set that holds it,
//!   WP-217; the unit holding each: a closure type's lambda owner, WK1 of fix round
//!   12), every namespace alias under `--from` in the use's qualifier (WK2), the
//!   using-declaration it was found through, and the using-directive ordinary lookup
//!   took. A content-keyed holder (`static_assert`, a using-enum)
//!   gets an `unkeyed` entry at its own spans, and a use held by a namespace (an
//!   explicit instantiation of a function) one at the member span holding it. A use
//!   that cannot be attributed to a unit fails the extract closed.

use std::collections::{HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData, TemplLinkKind};
use slip_kiln::kiln::ast::ids::{DeclId, NnsId, QualType, RawId};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::{Nns, TypeView};
use slip_kiln::kiln::ast::written_refs::{
    AdlSet, QualLink, REF_BUILTIN, RefLookup, RefQualifier, RefRole, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::source::Loc;
use slip_model::Digest;
use slip_model::transform::FileClass;

use super::{
    AliasRedecls, FileCache, FriendTies, NsCache, closure_text_owner, deduction_guide_template,
    is_synthetic_or_invalid, namespace_scope_unit, past_requires_body, unit_key_why,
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

/// Where a written reference's text is (its holder, `spec/ast.md` §18.3), as a unit.
pub(super) enum Holder {
    /// The namespace-scope unit whose text holds the reference.
    Unit(DeclId),
    /// Text no declaration holds (a namespace's or linkage block's own, an explicit
    /// instantiation of a function, a lambda owned by no declaration): attributed by
    /// position to the member span holding it.
    Text,
    /// Text outside every namespace (the translation unit's): it never moves.
    Outside,
}

/// The unit holding a reference whose `enclosing` is `e`: a parameter's function, a
/// template parameter's template, a closure's owner (as [`super::block_scope_ties`]
/// maps them), mapped to its namespace-scope unit.
fn holder_of(
    ast: &Ast,
    keys: &Keys<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    e: Option<DeclId>,
) -> Holder {
    let Some(e) = e else { return Holder::Text };
    match ast.decls.get(e).kind() {
        DeclKind::TranslationUnit => return Holder::Outside,
        DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => return Holder::Text,
        _ => {}
    }
    // A parameter of no function (the declarator of an explicit instantiation of a
    // function, which declares nothing) or a template parameter of no template: its
    // text is the namespace's.
    let Some(d) = closure_text_owner(ast, params, e) else { return Holder::Text };
    unit_holding(ast, keys, params, d)
}

/// WK1 (FR12): the unit whose text holds declaration `d`: its namespace-scope unit,
/// and, while that is a closure type (no unit: a lambda at namespace scope, in a
/// variable's initializer, an alias, a default argument, a template parameter's
/// default argument), the unit of the declaration owning the lambda
/// (`Ast::closure_owner`, through [`closure_text_owner`]). [`Holder::Text`] for a
/// closure owned by a namespace or linkage block (a `static_assert`'s, an expression
/// at namespace scope) or by a parameter of no function; [`Holder::Outside`] for one
/// owned by the translation unit.
pub(super) fn unit_holding(
    ast: &Ast,
    keys: &Keys<'_>,
    params: &mut Option<HashMap<DeclId, DeclId>>,
    d: DeclId,
) -> Holder {
    // N-L3: a requires-expression's body at namespace scope is looked past, to the
    // closure whose owner holds the requires-expression.
    let mut w = past_requires_body(ast, keys, d, namespace_scope_unit(ast, keys, d));
    for _ in 0..64 {
        let Some(owner) = ast.closure_owner(w) else { return Holder::Unit(w) };
        match ast.decls.get(owner).kind() {
            DeclKind::TranslationUnit => return Holder::Outside,
            DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                return Holder::Text;
            }
            _ => {}
        }
        let Some(t) = closure_text_owner(ast, params, owner) else { return Holder::Text };
        w = past_requires_body(ast, keys, t, namespace_scope_unit(ast, keys, t));
    }
    // A closure chain this deep is no shape a front end writes: its holder is unknown.
    Holder::Text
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

/// The innermost namespace enclosing class or enumeration `c` (primary context; the
/// translation unit for the global namespace), through enclosing classes, functions
/// and transparent scopes (KR19 item 13: climbs until Kiln exposes
/// `Ast::enclosing_namespace`).
fn enclosing_namespace(ast: &Ast, c: DeclId) -> Option<DeclId> {
    let mut x = ast.decls.get(c).ctx();
    for _ in 0..256 {
        let d = x?;
        match ast.decls.get(d).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => {
                return Some(ast.primary_context(d));
            }
            _ => x = ast.decls.get(d).ctx(),
        }
    }
    None
}

/// The outermost namespace reached from namespace `ns` by leaving inline namespaces:
/// `ns` itself unless it is inline. Two namespaces with the same root are in each
/// other's inline set ([basic.lookup.argdep]/3, last two sentences: an inline
/// namespace brings its enclosing namespace, a namespace its inline namespaces). Slip's
/// reading of Kiln's `AdlSet`, which does not say which entity brought a namespace
/// (ledger row 42).
fn inline_root(ast: &Ast, ns: DeclId) -> DeclId {
    let mut x = ns;
    for _ in 0..256 {
        let inline = ast.decls.namespace(x).is_some_and(NamespaceData::is_inline);
        let Some(p) = ast.decls.get(x).ctx().filter(|_| inline) else { return x };
        let Some(p) = member_namespace_of_ctx(ast, p) else { return x };
        x = p;
    }
    x
}

/// The namespace context `c` is or is in (through transparent linkage blocks via
/// Kiln's `Ast::redecl_context`), as a primary context.
fn member_namespace_of_ctx(ast: &Ast, c: DeclId) -> Option<DeclId> {
    let d = ast.redecl_context(c);
    matches!(ast.decls.get(d).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
        .then(|| ast.primary_context(d))
}

/// Why argument-dependent lookup's associated set does not say which associated
/// classes and enumerations a use depends on ([`adl_partners`]).
#[derive(Debug, PartialEq, Eq)]
enum AdlMiss {
    /// Kiln recorded no associated set for a use it says ADL found.
    NoSet,
    /// The set's namespaces hold neither the namespace of the declaration lookup
    /// found nor that of the entity: a use Kiln says ADL found, which its own set
    /// cannot have found (`Both` included).
    Unreached,
    /// The namespace is in the set, and no associated class or enumeration brings it
    /// (a template template argument's namespace, which the set does not name).
    Unattributed,
}

impl AdlMiss {
    fn message(&self, name: &str) -> String {
        let why = match self {
            AdlMiss::NoSet => "with no recorded associated set",
            AdlMiss::Unreached => {
                "while the recorded associated set holds neither its namespace nor that of \
                 the declaration lookup found"
            }
            AdlMiss::Unattributed => {
                "through a namespace that no recorded associated class or enumeration brings"
            }
        };
        format!(
            "unit_unknown: {name} under --from has no unit key and is found by \
             argument-dependent lookup {why}, so the units that must stay with it are \
             unknown (`spec/migrate.md` §4.4)"
        )
    }
}

/// WP-217: the associated classes and enumerations whose moving would change where
/// argument-dependent lookup looks for use `u` (`how` `Adl` or `Both`; none for any
/// other lookup), read from
/// Kiln's associated set (`AdlSet`, Kiln `spec/ast.md` §18.7.4). The use is reached
/// when the set's namespaces hold the namespace of the declaration lookup found or of
/// the entity (a using-declaration in an associated namespace, or the entity's own).
/// Its partners are the set's classes and enumerations whose innermost enclosing
/// namespace has the same [`inline_root`] as a reached namespace: the ones that bring
/// it. Kiln records the set, not which entity brought each namespace; that attribution
/// is Slip's (ledger row 42).
///
/// # Errors
///
/// [`AdlMiss`]: no set, a set that does not reach the use (`Both` as much as `Adl`), or
/// a reached namespace no class or enumeration brings.
fn adl_partners(ast: &Ast, u: &Use<'_>) -> Result<Vec<DeclId>, AdlMiss> {
    if !matches!(u.how, RefLookup::Adl | RefLookup::Both) {
        return Ok(Vec::new());
    }
    let set = u.adl.ok_or(AdlMiss::NoSet)?;
    let mut reached: Vec<DeclId> = Vec::new();
    for d in [u.found.unwrap_or(u.entity), u.entity] {
        if let Some(ns) = member_namespace(ast, d)
            && set.namespaces().contains(&ns)
        {
            let root = inline_root(ast, ns);
            if !reached.contains(&root) {
                reached.push(root);
            }
        }
    }
    if reached.is_empty() {
        return Err(AdlMiss::Unreached);
    }
    let partners: Vec<DeclId> = set
        .classes()
        .iter()
        .chain(set.enums())
        .copied()
        .filter(|&c| {
            enclosing_namespace(ast, c).is_some_and(|m| reached.contains(&inline_root(ast, m)))
        })
        .collect();
    if partners.is_empty() {
        return Err(AdlMiss::Unattributed);
    }
    Ok(partners)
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
struct Use<'r> {
    entry: WrittenRefId,
    entity: DeclId,
    found: Option<DeclId>,
    how: RefLookup,
    adl: Option<&'r AdlSet>,
    udir: Option<DeclId>,
}

/// Every resolved written reference, as relocate reads it: each main-table entry with
/// an entity (not a built-in candidate) and each specialization's row, with its lookup
/// kind (the default one when Kiln left it `None`), its argument-dependent set and its
/// using-directive.
fn written_uses(refs: &WrittenRefs) -> impl Iterator<Item = Use<'_>> + '_ {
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
            adl: refs.adl_set(id),
            udir: refs.using_directive(id),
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
            adl: refs.spec_adl_set(row),
            udir: row.udir,
        })
    });
    entries.chain(rows)
}

/// WJ2: ties every unit whose text uses a keyless unit by a name its holder's namespace
/// finds (unqualified, ADL, or relatively qualified) to it; see the module doc.
///
/// # Errors
///
/// `unit_unknown` for a use of a keyless unit found by ADL (`Adl` or `Both`) with no
/// argument-dependent set, with a set whose namespaces do not reach it, or through a
/// namespace no recorded associated class or enumeration brings ([`adl_partners`]).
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
    let mut uses: Vec<(DeclId, Use<'_>)> = Vec::new();
    for u in written_uses(refs) {
        let Some(r) = keyless_of(keys, ns_cache, file_cache, out, u.entity) else { continue };
        uses.push((r, u));
    }
    // A dependent name's definition lookup (`spec/ast.md` §18.12): each declaration it
    // found by ordinary lookup.
    for &(id, s) in refs.found_rows() {
        let e = refs.get(id);
        let set = refs.found_set(s);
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
            uses.push((r, Use { entry: id, entity: fd.decl, found, how, adl: None, udir: None }));
        }
    }
    using_decl_ties(ast, sm, keys, ns_cache, file_cache, out, &mut keyless_of);
    if uses.is_empty() {
        return Ok(());
    }
    let mut params: Option<HashMap<DeclId, DeclId>> = None;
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
    params: &mut Option<HashMap<DeclId, DeclId>>,
    redecls: &mut Option<AliasRedecls>,
    out: &mut FriendTies,
    r: DeclId,
    u: &Use<'_>,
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
    // ADL (WP-217): the associated classes and enumerations that bring the namespace
    // Kiln's set says the lookup looked in moving would take the lookup elsewhere.
    let partners = adl_partners(ast, u).map_err(|miss| miss.message(&name()))?;
    for c in partners {
        let cu = namespace_scope_unit(ast, keys, c);
        if cu == r || !ns_cache.under_from(ast, cu) {
            continue;
        }
        // WK1 (FR12): a closure type is no unit; the declaration owning its
        // lambda is (`inline auto mk = [] {...};`, `using L = decltype(...)`).
        match unit_holding(ast, keys, params, c) {
            Holder::Unit(h) => {
                if h != r && ns_cache.under_from(ast, h) {
                    tie_unit(ast, sm, keys, file_cache, out, r, h);
                }
            }
            Holder::Outside => {}
            Holder::Text => {
                return Err(format!(
                    "unit_unknown: {} under --from has no unit key and is found by \
                     argument-dependent lookup through a closure type owned by no \
                     declaration, so the unit that must stay with it is unknown \
                     (`spec/migrate.md` §4.4)",
                    name()
                ));
            }
        }
    }
    // WK2 (FR12): a namespace alias under `--from` anywhere in the use's qualifier
    // (`L::rf`, `legacy::L::rf`, `L::in::rf`) is a declaration the use's spelling
    // depends on: it stays with `r` whatever the holder does.
    if e.qualifier != RefQualifier::NONE {
        let redecls = redecls.get_or_insert_with(|| AliasRedecls::build(ast));
        alias_ties(ast, sm, keys, ns_cache, file_cache, params, redecls, out, r, e.qualifier)?;
    }
    let holder_tie = match u.how {
        RefLookup::Unqualified | RefLookup::Adl | RefLookup::Both => true,
        RefLookup::Qualified => relative_qualifier(ast, ns_cache, refs, e.qualifier),
        _ => false,
    };
    if !holder_tie {
        return Ok(());
    }
    match holder_of(ast, keys, params, e.enclosing) {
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
    // A use found through a using-declaration: `using_decl_ties` ties every
    // using-declaration naming `r` (an entry's `found` is the template, not the shadow,
    // when the entity is a specialisation found through one).
    // Found through a using-directive: the directive must stay with it.
    if let Some(ud) = u.udir
        && ns_cache.under_from(ast, ud)
    {
        let uu = namespace_scope_unit(ast, keys, ud);
        if uu != r {
            tie_unit(ast, sm, keys, file_cache, out, r, uu);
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
    params: &mut Option<HashMap<DeclId, DeclId>>,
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

/// F1 interim tie (WP-221 fix round 1, ledger row 45): every using-declaration under
/// `--from` at namespace scope that brings a function or function template into
/// namespace `N` is tied to the unit of every class and enumeration whose innermost
/// enclosing namespace is `N` (or in `N`'s inline set: the same [`inline_root`]). Those
/// are recorded at the using-declaration's spans (`by_class`), so under `stay legacy::F`
/// the using-declaration stays with `F`, or the plan refuses and pins: argument-dependent
/// lookup on a staying `F` finds the function through it from `legacy`
/// (`using detail::operator|;` beside `enum F`, LLVM's
/// `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` beside `FPClassTest`). Coarse on purpose:
/// it reads only Kiln's using-declaration targets (their kinds) and declaration
/// contexts, and computes no associated set or overload set, so it ties classes no use
/// reaches. One class staying for any reason (S2 included) keeps the using-declaration
/// and every class of `N`: on LLVM `lib/Support` with no policy, the classes of `llvm`
/// and `llvm::detail` (`BitmaskEnum.h`'s using-declarations, `using std::declval;`).
/// A using-declaration of a type or a variable ties nothing. Removed by the F1 Fable
/// revisit on Kiln's `AdlSet::namespaces()`.
pub(super) fn adl_using_ties(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    // Inline root of `N` -> the using-declarations bringing a function into `N`.
    let mut by_root: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
    for u in ast.decls.ids() {
        if ast.decls.get(u).kind() != DeclKind::Using
            || is_synthetic_or_invalid(ast, u)
            || !ns_cache.under_from(ast, u)
        {
            continue;
        }
        let Some(ns) = member_namespace(ast, u) else { continue };
        let brings_function = ast.using_named(u).any(|n| {
            let k = ast.decls.get(n.target).kind();
            k.is_function() || k == DeclKind::FunctionTemplate
        });
        if brings_function {
            let uu = namespace_scope_unit(ast, keys, u);
            by_root.entry(inline_root(ast, ns)).or_default().push(uu);
        }
    }
    if by_root.is_empty() {
        return;
    }
    let mut params: Option<HashMap<DeclId, DeclId>> = None;
    let mut done: HashSet<(DeclId, DeclId)> = HashSet::new();
    for c in ast.decls.ids() {
        if !matches!(
            ast.decls.get(c).kind(),
            DeclKind::CXXRecord
                | DeclKind::ClassTemplateSpecialization
                | DeclKind::ClassTemplatePartialSpecialization
                | DeclKind::Enum
        ) || is_synthetic_or_invalid(ast, c)
        {
            continue;
        }
        let Some(m) = enclosing_namespace(ast, c) else { continue };
        let Some(us) = by_root.get(&inline_root(ast, m)) else { continue };
        // A closure type is no unit: the declaration owning its lambda is (WK1).
        let Holder::Unit(h) = unit_holding(ast, keys, &mut params, c) else { continue };
        if !ns_cache.under_from(ast, h) {
            continue;
        }
        for &uu in us {
            if uu != h && done.insert((uu, h)) {
                tie_with_using(ast, sm, keys, file_cache, out, uu, h);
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
///   its span the namespace-scope unit of every target under `--from` (plus any qualifying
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
                && file_cache.loc_file(sm, ext.full.lo).is_some_and(|(_, c)| c == FileClass::Owned)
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
            } else if need_alias_refs
                && e.role == RefRole::NamespaceAlias
                && let Some(enc) = e.enclosing
            {
                alias_refs.entry(enc).or_default().push(id);
            }
        }
    }

    let mut entity_deps: Vec<(DeclId, DeclId)> = Vec::new();
    let mut ns_deps: Vec<(DeclId, &'static str, DeclId)> = Vec::new();

    for &d in &candidates {
        collect_macro_using_deps(
            ast,
            keys,
            ns_cache,
            &udir_refs,
            &alias_refs,
            d,
            &mut entity_deps,
            &mut ns_deps,
        )?;
    }

    for (uu, tu) in entity_deps {
        if uu != tu {
            tie_with_using(ast, sm, keys, file_cache, out, uu, tu);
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
                let tu = namespace_scope_unit(ast, keys, n.target);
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
                let tu = namespace_scope_unit(ast, keys, td);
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
            let tu = namespace_scope_unit(ast, keys, e);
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

/// [`adl_using_ties`]: class or enumeration unit `h` and using-declaration unit `uu`
/// keep one disposition. A keyed `uu` writes `h` at its spans (`by_class`); a keyless
/// `uu` (its block is pinned) holds `h` at its spans; a keyless `h` (pinned) holds `uu`.
fn tie_with_using(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    out: &mut FriendTies,
    uu: DeclId,
    h: DeclId,
) {
    match (unit_key_why(ast, sm, keys, file_cache, uu), unit_key_why(ast, sm, keys, file_cache, h))
    {
        (_, Err(None)) => {}
        (Ok(uk), Ok(hk)) => {
            if uk != hk {
                out.by_class.entry(uk).or_default().insert(hk);
            }
        }
        (Err(_), Ok(hk)) => out.tie(uu, hk),
        (_, Err(Some(cause))) => {
            out.label(ast, h, &cause);
            tie_unit(ast, sm, keys, file_cache, out, h, uu);
        }
    }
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
    use slip_kiln::kiln::ast::written_refs::{RefRole, SPEC_BUILTIN};
    use slip_kiln::tree::Tree;

    use super::*;

    /// What [`adl_partners`] gives for a use.
    type Got = (RefLookup, Result<Vec<String>, AdlMiss>);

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

    /// Runs `f` over the AST and every written use whose entity's display name is
    /// `callee` (with or without its parameter list).
    fn with_uses<R: Send>(
        tag: &str,
        src: &str,
        callee: &str,
        f: impl Fn(&Ast, &Use<'_>) -> R + Send + Sync,
    ) -> Vec<R> {
        let got = with_ast(tag, src, |ast| {
            written_uses(&ast.written_refs)
                .filter(|u| {
                    let n = slip_digest::display_name(ast, u.entity);
                    n == callee || n.starts_with(&format!("{callee}("))
                })
                .map(|u| f(ast, &u))
                .collect::<Vec<R>>()
        });
        assert!(!got.is_empty(), "{tag}: no use of {callee}");
        got
    }

    fn partners(tag: &str, src: &str, callee: &str) -> Vec<Got> {
        with_uses(tag, src, callee, |ast, u| {
            let names = adl_partners(ast, u)
                .map(|v| v.into_iter().map(|c| slip_digest::display_name(ast, c)).collect());
            (u.how, names)
        })
    }

    /// The class `A` brings `legacy` through the inline namespace `v1`
    /// ([basic.lookup.argdep]/3): `A` is `rf`'s partner although its own namespace
    /// is not `rf`'s. The class-path prefix test (before WP-217) missed it and refused.
    #[test]
    fn adl_partner_through_an_inline_namespace() {
        let got = partners(
            "wp217-adl-inline",
            "namespace legacy { inline namespace v1 { struct A {}; } int rf(A) { return 1; } }\n\
             int u() { return rf(legacy::A{}); }\n",
            "legacy::rf",
        );
        assert_eq!(got, vec![(RefLookup::Adl, Ok(vec!["legacy::A".to_owned()]))]);
    }

    /// `X` is in a namespace enclosing `rf`'s, and brings only `legacy`, which `rf`
    /// is not in: it is no partner. The class-path prefix test (before WP-217) tied it.
    #[test]
    fn adl_no_partner_from_an_enclosing_namespace() {
        let got = partners(
            "wp217-adl-enclosing",
            "namespace legacy { struct X {}; namespace d { struct Y {}; int rf(X, Y) { return 1; } } }\n\
             int u() { return rf(legacy::X{}, legacy::d::Y{}); }\n",
            "legacy::d::rf",
        );
        assert_eq!(got, vec![(RefLookup::Adl, Ok(vec!["legacy::d::Y".to_owned()]))]);
    }

    /// A use found by `Both` whose recorded set does not reach the declaration is an
    /// error, as for `Adl` (before WP-217, `Both` was silently not tied). So is a set
    /// that reaches it through no class or enumeration, and a missing set. Ordinary
    /// lookup alone needs no set.
    #[test]
    fn adl_misses_are_errors_for_both_and_adl() {
        let got = with_uses(
            "wp217-adl-miss",
            "namespace other { struct Z {}; }\n\
             namespace legacy { struct A {}; int rf(A) { return 1; } }\n\
             int u() { return rf(legacy::A{}); }\n",
            "legacy::rf",
            |ast, u| {
                let legacy = member_namespace(ast, u.entity).unwrap();
                let a = u.adl.unwrap().classes()[0];
                let other = ast
                    .decls
                    .ids()
                    .find(|&d| slip_digest::display_name(ast, d) == "other")
                    .unwrap();
                let z = ast
                    .decls
                    .ids()
                    .find(|&d| slip_digest::display_name(ast, d) == "other::Z")
                    .unwrap();
                let unreached = AdlSet::new(&[other], &[z], &[]);
                let unattributed = AdlSet::new(&[legacy], &[z], &[]);
                let reached = AdlSet::new(&[legacy], &[a], &[]);
                let run = |how, adl| {
                    let v = Use {
                        entry: u.entry,
                        entity: u.entity,
                        found: u.found,
                        how,
                        adl,
                        udir: None,
                    };
                    adl_partners(ast, &v).map(|p| p.len())
                };
                vec![
                    run(RefLookup::Both, Some(&unreached)),
                    run(RefLookup::Adl, Some(&unreached)),
                    run(RefLookup::Both, Some(&unattributed)),
                    run(RefLookup::Both, None),
                    run(RefLookup::Adl, None),
                    run(RefLookup::Both, Some(&reached)),
                    run(RefLookup::Unqualified, None),
                ]
            },
        );
        assert_eq!(
            got[0],
            vec![
                Err(AdlMiss::Unreached),
                Err(AdlMiss::Unreached),
                Err(AdlMiss::Unattributed),
                Err(AdlMiss::NoSet),
                Err(AdlMiss::NoSet),
                Ok(1),
                Ok(0),
            ]
        );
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

    /// The recorded associated set of each use of `callee`, as relocate reads it
    /// (`written_uses`); `None` for a use with no set.
    fn adl_sets(tag: &str, src: &str, callee: &str) -> Vec<Names> {
        with_uses(tag, src, callee, |ast, u| set_names(ast, u.adl))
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
                    .map(|(id, _)| set_names(ast, refs.adl_set(id)));
                let spec = refs
                    .specs()
                    .filter(|(_, r)| {
                        op(r.entry) && (r.entity.is_none() || r.flags & SPEC_BUILTIN != 0)
                    })
                    .map(|(_, r)| set_names(ast, refs.spec_adl_set(r)));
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

    /// WP-230: `member_namespace_of_ctx`, `member_namespace` and
    /// `enclosing_namespace` step through transparent linkage specifications
    /// via Kiln's `Ast::redecl_context` and `Ast::primary_context`. With
    /// `inline namespace v1` and `rf` inside `extern "C++"` inside `legacy`,
    /// `inline_root` reaches `legacy` through `member_namespace_of_ctx` and
    /// `member_namespace(rf)` reaches `legacy`, so `rf`'s partner is attributed
    /// to `legacy::A`. Kills replacing `redecl_context` with bare `ctx()` in
    /// `member_namespace_of_ctx` and `member_namespace`.
    #[test]
    fn wp230_keyless_enclosing_and_member_namespace_through_extern_c() {
        let got = partners(
            "wp230-keyless-extern-c",
            "namespace legacy {\n\
               inline namespace v1 {\n\
                 extern \"C++\" { struct A { int x; }; }\n\
               }\n\
               extern \"C++\" { int rf(A) { return 1; } }\n\
             }\n\
             int u() { return rf(legacy::A{1}); }\n",
            "legacy::rf",
        );
        assert_eq!(got, vec![(RefLookup::Adl, Ok(vec!["legacy::A".to_owned()]))]);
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
}
