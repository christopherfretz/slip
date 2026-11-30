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
//!   found it (the unit holding each: a closure type's lambda owner, WK1 of fix round
//!   12), every namespace alias under `--from` in the use's qualifier (WK2), the
//!   using-declaration it was found through, and the using-directive ordinary lookup
//!   took. A content-keyed holder (`static_assert`, a using-enum)
//!   gets an `unkeyed` entry at its own spans, and a use held by a namespace (an
//!   explicit instantiation of a function) one at the member span holding it. A use
//!   that cannot be attributed to a unit fails the extract closed.

use std::collections::HashMap;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::written_refs::{
    AdlSet, QualLink, REF_BUILTIN, RefLookup, RefQualifier, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::source::Loc;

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
    let mut c = ast.decls.get(d).ctx();
    for _ in 0..64 {
        let Some(x) = c else { return false };
        match ast.decls.get(x).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => return true,
            DeclKind::Enum | DeclKind::LinkageSpec | DeclKind::Export => {
                c = ast.decls.get(x).ctx();
            }
            _ => return false,
        }
    }
    false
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

/// WJ2: ties every unit whose text uses a keyless unit by a name its holder's namespace
/// finds (unqualified, ADL, or relatively qualified) to it; see the module doc.
///
/// # Errors
///
/// `unit_unknown` for a use of a keyless unit found by ADL with no argument-dependent
/// set, or one through an associated namespace no recorded associated class or
/// enumeration is in.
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
    for (id, e) in refs.iter() {
        let Some(entity) = e.entity else { continue };
        if e.flags & REF_BUILTIN != 0 {
            continue;
        }
        let Some(r) = keyless_of(keys, ns_cache, file_cache, out, entity) else { continue };
        let how = if e.how == RefLookup::None { e.default_how() } else { e.how };
        let u = Use {
            entry: id,
            entity,
            found: e.found,
            how,
            adl: refs.adl_set(id),
            udir: refs.using_directive(id),
        };
        uses.push((r, u));
    }
    for (_, row) in refs.specs() {
        let Some(entity) = row.entity else { continue };
        let e = refs.get(row.entry);
        let Some(r) = keyless_of(keys, ns_cache, file_cache, out, entity) else { continue };
        let how = if row.how == RefLookup::None { row.default_how(e) } else { row.how };
        let u = Use {
            entry: row.entry,
            entity,
            found: row.found,
            how,
            adl: refs.spec_adl_set(row),
            udir: row.udir,
        };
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
    let adl = matches!(u.how, RefLookup::Adl | RefLookup::Both);
    // ADL: an associated class or enumeration in `r`'s namespace (or one enclosing it
    // through inline namespaces) moving would take the lookup elsewhere.
    if adl {
        let r_path = ns_cache.path_with_anon(ast, r);
        let mut reached = false;
        if let Some(set) = u.adl {
            for &c in set.classes().iter().chain(set.enums()) {
                let cu = namespace_scope_unit(ast, keys, c);
                if !r_path.starts_with(&ns_cache.path_with_anon(ast, cu)) {
                    continue;
                }
                reached = true;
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
        }
        if !reached && u.how == RefLookup::Adl {
            return Err(format!(
                "unit_unknown: {} under --from has no unit key and is found by \
                 argument-dependent lookup through no recorded associated class or \
                 enumeration in its namespace, so the units that must stay with it are \
                 unknown (`spec/migrate.md` §4.4)",
                name()
            ));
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
