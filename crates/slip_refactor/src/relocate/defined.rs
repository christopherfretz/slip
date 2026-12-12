//! Defined / declared-only (`FACT_KIND_DEFINED`) and used-declared-only
//! (`FACT_KIND_USED_DECLARED_ONLY`) raw fact writers (`09` §4 S2, SF1 & SF2).
//!
//! - SF1: records ONLY declarations in owned (non-read-only) files.
//! - SF2 (`7b130c29`, `09` §4 S2): a class member is not a unit; declared-only
//!   class members are recorded in `DefinedFact::declared_only_members` with
//!   their enclosing namespace-scope class unit and `is_virtual`, while
//!   `UsedDeclaredOnlyFact` records declared-only class members used in this
//!   translation unit (explicit reference, call, address-of, or implicit call
//!   such as copy/move ctor, conversion, destructor, new/delete, static data
//!   member, plus incomplete use records).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::abi::emission::{
    Always, Elsewhere, Emission, EmissionOpts, EmissionQuery, OnUse,
};
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::attr::AttrKind;
use slip_kiln::kiln::ast::decl::{
    DeclFlags, DeclKind, Defaulted, FriendKind, TemplLinkKind, VarStorage,
};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::ids::{DeclId, ExprId, ListId};
use slip_kiln::kiln::ast::linkage::Linkage;
use slip_kiln::kiln::ast::names::{DeclName, DeclNameView};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::{TypeNames, TypeView};
use slip_kiln::kiln::ast::{AttrId, QualType};
use slip_model::Digest;
use slip_model::migrate::{DeclaredOnlyMember, DefinedFact, MigrateRule, UsedDeclaredOnlyFact};
use slip_model::transform::{FileClass, is_file_path};

use super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit};

#[derive(Default)]
struct PerFileDefined {
    defined: BTreeSet<Digest>,
    declared_only: BTreeSet<Digest>,
    declared_only_members: BTreeMap<Digest, DeclaredOnlyMember>,
}

#[derive(Default)]
struct PerFileUsed {
    used: BTreeSet<Digest>,
    incomplete: bool,
}

#[allow(
    clippy::too_many_lines,
    reason = "collects owned defined/declared-only declarations and declared-only member uses"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    _rule: &MigrateRule,
    pp_complete: bool,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<Collected, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut per_file: BTreeMap<Vec<u8>, PerFileDefined> = BTreeMap::new();

    // TU-wide index of declared-only class members (used only if non-empty, keeping
    // overhead zero when a TU has no declared-only members under `--from`).
    let mut member_entity_to_key: HashMap<DeclId, Digest> = HashMap::new();
    // Enclosing class entity -> declared-only destructor key (for implicit dtor calls).
    let mut class_to_dtor_key: HashMap<DeclId, Digest> = HashMap::new();
    // Unqualified member name bytes -> keys of declared-only members with that name
    // (for dependent member accesses whose use record is incomplete).
    let mut name_to_member_keys: HashMap<String, Vec<Digest>> = HashMap::new();
    // Set of member keys defined in this TU (no need to emit as used-declared-only if defined here).
    let mut defined_in_tu: HashSet<Digest> = HashSet::new();
    // WP-217 (ledger row 13): the declarations behind each watched member key, for the
    // cross-check of the use scan against Kiln's odr-use bit (`DeclFlags::USED`), and
    // the keys of virtual members (counted as used whatever the scan says, `09` §4 S2).
    let mut watched_decls: BTreeMap<Digest, Vec<DeclId>> = BTreeMap::new();
    let mut virtual_keys: HashSet<Digest> = HashSet::new();

    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.has(DeclFlags::INVALID) {
            // WP-295 B2: a silent substitution failure (an invalid declaration made under
            // a SFINAE trap, no error printed: Kiln's `DeclArena::subst_failed`) is how
            // overload resolution discards a candidate, not a hole in the translation
            // unit, so it leaves the use record complete. Any other invalid declaration
            // means Kiln printed an error (Kiln's invariant, `kiln/spec/ast.md` §4.1
            // "Silent failures"), so `unit.errors() > 0` below already makes the record
            // incomplete (review of WP-295, N-3: the flag this set was redundant).
            continue;
        }
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        // Kiln WP-4738 gives a later explicit instantiation directive of a function,
        // variable or member its own redeclaration, which records only where the
        // directive is written. It declares nothing the specialisation's own
        // declaration does not, and whether the specialisation is emitted here is
        // that declaration's answer (`governing_explicit_inst`).
        if node.misc().expl_inst_directive() {
            continue;
        }
        // Skip template patterns and declarations in dependent template contexts, except
        // (WP-175 FR9 item 8) the pattern of a namespace-scope function or variable
        // template: it is the template's declaration, so a template declared only (its
        // definition and explicit instantiations in a library not rebuilt) is declared
        // only whether or not an observer instantiates it (`09` §4 S2).
        let pattern = matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _)));
        if pattern && !is_namespace_template_pattern(ast, keys, d) {
            continue;
        }
        if node.has(DeclFlags::DEPENDENT_CTX) && !pattern {
            continue;
        }
        let kind = node.kind();
        let is_func = matches!(
            kind,
            DeclKind::Function
                | DeclKind::CXXMethod
                | DeclKind::CXXConstructor
                | DeclKind::CXXDestructor
                | DeclKind::CXXConversion
        );
        let is_var = matches!(kind, DeclKind::Var | DeclKind::VarTemplateSpecialization);
        // Kiln gives every class specialization `DeclKind::CXXRecord` (re-check d, N-1).
        let is_class = kind == DeclKind::CXXRecord;
        if !is_func && !is_var && !is_class {
            continue;
        }
        if is_class && ast.first(d) != d {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        // Only external linkage entities under `--from` (09 §4 S2).
        if ast.linkage(d) != Linkage::External {
            continue;
        }
        if ast.decls.builtin_id(d).is_some() {
            continue;
        }
        // SF1: record ONLY declarations in owned (non-read-only) files.
        let Some((file, class)) = file_cache.expansion_file(sm, node.loc()) else { continue };
        if class == FileClass::ReadOnly {
            continue;
        }

        if is_class {
            if let Some(rec) = class_emission(ast, keys, d)? {
                let entry = per_file.entry(file).or_default();
                match rec {
                    ClassRecord::Defined(k) => {
                        entry.defined.insert(k);
                        defined_in_tu.insert(k);
                    }
                    ClassRecord::Member(m) => {
                        entry.declared_only_members.entry(m.member).or_insert(m);
                    }
                }
            }
            continue;
        }
        if is_func && has_gnu_inline(ast, d) {
            return Err(format!(
                "unit_unknown: kiln/emission: gnu_inline: {} under --from is a GNU inline \
                 function, whose definition this translation unit does not emit, and Kiln \
                 does not yet say where its symbol comes from (`09` §4 S2; ledger row 43, \
                 Kiln WP-3867)",
                slip_digest::display_name(ast, d)
            ));
        }

        let e = keys.entity(d);
        if class == FileClass::Rebuilt && !keys.owned(e) {
            // `spec/verify.md` §2.1 (R2.2): C-linkage entities in a rebuilt file are read-only,
            // not owned, so they are skipped just like declarations in `FileClass::ReadOnly`.
            continue;
        }
        let Ok(key_id) = keys.key_id(e) else { continue };

        // WP-295 D-B (a): an implicit instantiation (or a member of one) is emitted by
        // every translation unit that uses it, from its pattern's body; with that body
        // in an owned file it moves along, so it is not declared only here, whether this
        // unit instantiated it or not. Nor is it `defined`: a unit that uses it emits a
        // discardable copy, which does not provide the symbol to another observer that
        // needs it from elsewhere (an explicit instantiation declaration; W-5).
        if is_func && emitted_where_used(ast, sm, file_cache, d)? {
            continue;
        }
        let is_def =
            if is_func { is_func_defined_here(ast, d)? } else { is_var_definition(ast, d) };

        let entry = per_file.entry(file).or_default();
        if is_def {
            entry.defined.insert(key_id);
            defined_in_tu.insert(key_id);
            continue;
        }

        // SF2 & WA5: distinguish namespace-scope units from class members, template
        // instantiations (WA3), and declared-only hidden friends (`09` §2 & §4 S2/S4, WA5).
        // A hidden friend (declared only inside a class with `FriendKind::Undeclared` on
        // every redeclaration) belongs to its lexical class's namespace-scope unit.
        let mut unit_decl = if is_func && is_hidden_friend(ast, d, e) {
            let lex = ast.decls.lexical_ctx(d).expect("hidden friend has lexical record");
            namespace_scope_unit(ast, keys, lex)
        } else {
            namespace_scope_unit(ast, keys, d)
        };
        // MF3 (FR4): an instantiation of a hidden friend function template maps to the
        // template, which is itself a hidden friend: its unit is its lexical class's (WA5).
        if is_func
            && unit_decl != e
            && let Some(class) = hidden_friend_template_class(ast, unit_decl)
        {
            unit_decl = namespace_scope_unit(ast, keys, class);
        }
        if unit_decl == e {
            entry.declared_only.insert(key_id);
        } else if let Ok(unit_key) = keys.key_id(unit_decl)
            && unit_key != key_id
        {
            let is_virtual = is_func
                && (ast.decls.function(d).is_some_and(|f| f.spec.is_virtual())
                    || ast.decls.function(e).is_some_and(|f| f.spec.is_virtual()));
            entry
                .declared_only_members
                .entry(key_id)
                .and_modify(|cur| {
                    cur.is_virtual |= is_virtual;
                })
                .or_insert_with(|| DeclaredOnlyMember {
                    member: key_id,
                    unit: unit_key,
                    is_virtual,
                    name: slip_digest::display_name(ast, e),
                });
            member_entity_to_key.insert(e, key_id);
            watched_decls.entry(key_id).or_default().push(d);
            if is_virtual {
                virtual_keys.insert(key_id);
            }
            if kind == DeclKind::CXXDestructor
                && let Some(class_ctx) = ast.decls.get(e).ctx()
            {
                let class_ent = keys.entity(class_ctx);
                class_to_dtor_key.insert(class_ent, key_id);
            }
            let mut mname = String::new();
            ast.write_decl_name(e, false, &mut mname);
            if !mname.is_empty() {
                name_to_member_keys.entry(mname).or_default().push(key_id);
            }
        }
    }

    // Remove members that were defined elsewhere in this same TU from the use-watch map.
    member_entity_to_key.retain(|_, k| !defined_in_tu.contains(k));
    class_to_dtor_key.retain(|_, k| !defined_in_tu.contains(k));
    watched_decls.retain(|k, _| !defined_in_tu.contains(k));

    // Build `DefinedFact` per file (within one file, a definition dominates a forward declaration).
    let mut def_out = BTreeMap::new();
    for (file, mut acc) in per_file {
        for k in &acc.defined {
            acc.declared_only.remove(k);
            acc.declared_only_members.remove(k);
        }
        for k in &acc.declared_only {
            acc.declared_only_members.remove(k);
        }
        if !acc.defined.is_empty()
            || !acc.declared_only.is_empty()
            || !acc.declared_only_members.is_empty()
        {
            def_out.insert(
                file,
                DefinedFact {
                    defined: acc.defined.into_iter().collect(),
                    declared_only: acc.declared_only.into_iter().collect(),
                    declared_only_members: acc.declared_only_members.into_values().collect(),
                },
            );
        }
    }

    // SF2: collect `UsedDeclaredOnlyFact` (explicit + implicit uses & incomplete use records).
    let mut used_by_file: BTreeMap<Vec<u8>, PerFileUsed> = BTreeMap::new();
    let main_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));

    if (!pp_complete || unit.errors() > 0)
        && let Some(mf) = &main_file
    {
        used_by_file.entry(mf.clone()).or_default().incomplete = true;
    }

    if !member_entity_to_key.is_empty() {
        let record_use = |used_by_file: &mut BTreeMap<Vec<u8>, PerFileUsed>,
                          loc: slip_kiln::kiln::source::Loc,
                          key: Digest,
                          fc: &mut FileCache<'_>| {
            let file = fc.expansion_file(sm, loc).map(|(p, _)| p).or_else(|| main_file.clone());
            if let Some(f) = file {
                used_by_file.entry(f).or_default().used.insert(key);
            }
        };

        // 1. Scan all expressions once for explicit references, calls, address-of,
        //    ctor/copy/move/conversion calls, temporaries, new/delete, throw and unresolved uses.
        for raw_idx in 1..=ast.exprs.len() {
            let Some(eid) = ExprId::try_new(u32::try_from(raw_idx).unwrap_or(0)) else { continue };
            let en = ast.exprs.get(eid);
            let loc = en.loc();
            match en.kind() {
                ExprKind::DeclRefExpr
                | ExprKind::CXXConstructExpr
                | ExprKind::CXXTemporaryObjectExpr
                | ExprKind::CXXInheritedCtorInitExpr => {
                    if let Some(raw_d) = DeclId::try_new(en.a()) {
                        let target = keys.entity(ast.strip_shadow(raw_d));
                        if let Some(&mk) = member_entity_to_key.get(&target) {
                            record_use(&mut used_by_file, loc, mk, file_cache);
                        }
                    }
                }
                ExprKind::MemberExpr | ExprKind::CXXBindTemporaryExpr => {
                    if let Some(raw_d) = DeclId::try_new(en.b()) {
                        let target = keys.entity(ast.strip_shadow(raw_d));
                        if let Some(&mk) = member_entity_to_key.get(&target) {
                            record_use(&mut used_by_file, loc, mk, file_cache);
                        }
                    }
                }
                ExprKind::CXXNewExpr => {
                    let nx = ast.exprs.new_extra(eid);
                    for raw_d in [nx.operator_new, nx.operator_delete].into_iter().flatten() {
                        let target = keys.entity(ast.strip_shadow(raw_d));
                        if let Some(&mk) = member_entity_to_key.get(&target) {
                            record_use(&mut used_by_file, loc, mk, file_cache);
                        }
                    }
                }
                ExprKind::CXXDeleteExpr => {
                    if let Some(raw_d) = DeclId::try_new(en.b()) {
                        let target = keys.entity(ast.strip_shadow(raw_d));
                        if let Some(&mk) = member_entity_to_key.get(&target) {
                            record_use(&mut used_by_file, loc, mk, file_cache);
                        }
                    }
                    // `delete p;` implicitly invokes `~C()` on the pointee class `C`.
                    if !class_to_dtor_key.is_empty()
                        && let Some(op_e) = ExprId::try_new(en.a())
                        && let Some(rec) = pointee_record(ast, ast.exprs.get(op_e).ty())
                    {
                        let rec_ent = keys.entity(rec);
                        if let Some(&dk) = class_to_dtor_key.get(&rec_ent) {
                            record_use(&mut used_by_file, loc, dk, file_cache);
                        }
                    }
                }
                ExprKind::CXXThrowExpr => {
                    if !class_to_dtor_key.is_empty()
                        && let Some(op_e) = ExprId::try_new(en.a())
                        && let Some(rec) = held_record(ast, ast.exprs.get(op_e).ty())
                    {
                        let rec_ent = keys.entity(rec);
                        if let Some(&dk) = class_to_dtor_key.get(&rec_ent) {
                            record_use(&mut used_by_file, loc, dk, file_cache);
                        }
                    }
                }
                ExprKind::UnresolvedLookupExpr => {
                    if let Some(list) = ListId::try_new(en.b()) {
                        for raw_d in ast.lists.iter::<DeclId>(list) {
                            let target = keys.entity(ast.strip_shadow(raw_d));
                            if let Some(&mk) = member_entity_to_key.get(&target) {
                                record_use(&mut used_by_file, loc, mk, file_cache);
                            }
                        }
                    }
                }
                ExprKind::UnresolvedMemberExpr => {
                    // Unsupported/unresolved member access in owned code -> incomplete use record.
                    if let Some((f, class)) = file_cache.expansion_file(sm, loc)
                        && class != FileClass::ReadOnly
                    {
                        used_by_file.entry(f).or_default().incomplete = true;
                    }
                }
                ExprKind::CXXDependentScopeMemberExpr => {
                    // Dependent member access in owned code: if its name matches a declared-only
                    // member, conservatively count that member as used. WP-295 D-B (b): a
                    // dependent access is in an uninstantiated template pattern (Kiln builds
                    // it type-dependent, [temp.dep.expr]/5); it is no use, and the
                    // instantiations, which resolve it, are scanned, so another name does not
                    // make the use record incomplete.
                    if let Some((f, class)) = file_cache.expansion_file(sm, loc)
                        && class != FileClass::ReadOnly
                        && let Some(raw_name) = DeclName::from_raw(en.b())
                    {
                        match ast.names.view(raw_name) {
                            DeclNameView::Identifier(sym) => {
                                let name = ast.symbols().as_str(sym);
                                if let Some(mkeys) = name_to_member_keys.get(name) {
                                    let entry = used_by_file.entry(f).or_default();
                                    for &mk in mkeys {
                                        entry.used.insert(mk);
                                    }
                                }
                            }
                            _ if en.is_type_dependent() => {}
                            _ => {
                                used_by_file.entry(f).or_default().incomplete = true;
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // 2. Implicit destructor invocations on variables, by-value parameters of defined
        //    functions, and bases/fields of classes with destructors.
        if !class_to_dtor_key.is_empty() {
            for d in ast.decls.ids() {
                let node = ast.decls.get(d);
                if node.has(DeclFlags::INVALID) || node.has(DeclFlags::DEPENDENT_CTX) {
                    continue;
                }
                match node.kind() {
                    DeclKind::Var => {
                        if is_var_definition(ast, d)
                            && let Some(ty) = node.ty()
                            && let Some(rec) = held_record(ast, ty)
                        {
                            let rec_ent = keys.entity(rec);
                            if let Some(&dk) = class_to_dtor_key.get(&rec_ent) {
                                record_use(&mut used_by_file, node.loc(), dk, file_cache);
                            }
                        }
                    }
                    DeclKind::ParmVar => {
                        if let Some(fn_ctx) = node.ctx()
                            && ast.decls.function(fn_ctx).is_some_and(|f| f.body.is_some())
                            && let Some(ty) = node.ty()
                            && let Some(rec) = held_record(ast, ty)
                        {
                            let rec_ent = keys.entity(rec);
                            if let Some(&dk) = class_to_dtor_key.get(&rec_ent) {
                                record_use(&mut used_by_file, node.loc(), dk, file_cache);
                            }
                        }
                    }
                    DeclKind::Field => {
                        if let Some(ty) = node.ty()
                            && let Some(rec) = held_record(ast, ty)
                        {
                            let rec_ent = keys.entity(rec);
                            if let Some(&dk) = class_to_dtor_key.get(&rec_ent)
                                && let Some(owner_cls) = node.ctx()
                                && class_destroys_subobjects(ast, owner_cls)
                            {
                                record_use(&mut used_by_file, node.loc(), dk, file_cache);
                            }
                        }
                    }
                    DeclKind::CXXRecord | DeclKind::ClassTemplateSpecialization => {
                        if ast.definition(d) == Some(d) && class_destroys_subobjects(ast, d) {
                            for base in ast.decls.bases(d, &ast.lists) {
                                if let Some(rec) = held_record(ast, base.ty) {
                                    let rec_ent = keys.entity(rec);
                                    if let Some(&dk) = class_to_dtor_key.get(&rec_ent) {
                                        record_use(&mut used_by_file, node.loc(), dk, file_cache);
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let CrossCheck { unconfirmed: used_unconfirmed, attributed: used_attributed } =
        cross_check_uses(
            ast,
            &watched_decls,
            &virtual_keys,
            main_file.as_deref(),
            &mut used_by_file,
        )?;

    let mut used_out = BTreeMap::new();
    for (file, acc) in used_by_file {
        if !acc.used.is_empty() || acc.incomplete {
            used_out.insert(
                file,
                UsedDeclaredOnlyFact {
                    used: acc.used.into_iter().collect(),
                    incomplete: acc.incomplete,
                },
            );
        }
    }

    Ok(Collected { defined: def_out, used: used_out, used_unconfirmed, used_attributed })
}

/// What [`collect`] writes: the defined and used-declared-only facts per file, and the
/// two counts of [`cross_check_uses`].
pub(super) struct Collected {
    pub(super) defined: BTreeMap<Vec<u8>, DefinedFact>,
    pub(super) used: BTreeMap<Vec<u8>, UsedDeclaredOnlyFact>,
    pub(super) used_unconfirmed: u64,
    pub(super) used_attributed: u64,
}

/// The counts of [`cross_check_uses`].
struct CrossCheck {
    /// Members the scan found used that Kiln does not mark odr-used.
    unconfirmed: u64,
    /// Members Kiln marks odr-used that the scan placed nowhere, recorded as used in the
    /// main file.
    attributed: u64,
}

/// WP-217 (audit row 3, R4; ledger row 13): the use scan above is Slip's stand-in for
/// a use-site record Kiln does not keep ([KR20](../../../../docs/requests/KR20-use-site-record.md)).
/// Kiln records whether a declaration is odr-used ([basic.def.odr]), `DeclFlags::USED`
/// on its first declaration (Kiln `Sema::mark_used`), and that bit is the cross-check:
///
/// - Kiln says used and the scan placed no use (an implicit use it does not emulate,
///   such as `new M[2]`'s destructor): the member is recorded as used in the
///   translation unit's main file, and counted (`attributed`). The fold reads `used`
///   only as a union over every blob (`spec/migrate.md` §4.3 S2), so the file a use is
///   recorded in does not change the stay set; WP-217 fix round 1 (review MF-1)
///   replaced the refusal this was. With no main file to record it in, the extract
///   fails closed (`use_unplaced`), naming the member. A virtual member is exempt (it
///   counts as used whatever the scan says), and so is a translation unit whose use
///   record is already incomplete (it counts every member it sees as used).
/// - The scan found a use and Kiln says not used (an unevaluated operand, a dependent
///   name matched by spelling): counted (`unconfirmed`), not refused; an over-pin.
fn cross_check_uses(
    ast: &Ast,
    watched: &BTreeMap<Digest, Vec<DeclId>>,
    virtual_keys: &HashSet<Digest>,
    main_file: Option<&[u8]>,
    used_by_file: &mut BTreeMap<Vec<u8>, PerFileUsed>,
) -> Result<CrossCheck, String> {
    let mut out = CrossCheck { unconfirmed: 0, attributed: 0 };
    if watched.is_empty() {
        return Ok(out);
    }
    let incomplete = used_by_file.values().any(|u| u.incomplete);
    let scanned: HashSet<Digest> =
        used_by_file.values().flat_map(|u| u.used.iter().copied()).collect();
    let odr_used = |d: DeclId| {
        ast.decls.get(d).has(DeclFlags::USED) || ast.decls.get(ast.first(d)).has(DeclFlags::USED)
    };
    for (key, decls) in watched {
        let kiln = decls.iter().any(|&d| odr_used(d));
        let scan = scanned.contains(key);
        if kiln && !scan && !incomplete && !virtual_keys.contains(key) {
            let Some(mf) = main_file.filter(|f| is_file_path(f)) else {
                return Err(format!(
                    "unit_unknown: use_unplaced: {} under --from is declared only, and Kiln \
                     marks it odr-used in this translation unit while the use scan found no \
                     use of it, and the translation unit has no main file to record the use \
                     in (`09` §4 S2; ledger row 13)",
                    slip_digest::display_name(ast, decls[0])
                ));
            };
            used_by_file.entry(mf.to_vec()).or_default().used.insert(*key);
            out.attributed += 1;
        }
        if scan && !kiln {
            out.unconfirmed += 1;
        }
    }
    Ok(out)
}

/// Unwraps array types (NOT references or pointers) to find an owned value record `DeclId`.
fn held_record(ast: &Ast, q: QualType) -> Option<DeclId> {
    let types = &ast.types;
    let mut cur = q;
    for _ in 0..64 {
        cur = match types.canonical_view(cur) {
            TypeView::ConstantArray(a) => a.elem,
            TypeView::IncompleteArray(x)
            | TypeView::VariableArray { elem: x, .. }
            | TypeView::DependentSizedArray { elem: x, .. } => x,
            _ => return types.as_record(cur),
        };
    }
    None
}

/// Unwraps one pointer level (for `delete p`) and any nested arrays to a record `DeclId`.
fn pointee_record(ast: &Ast, q: QualType) -> Option<DeclId> {
    match ast.types.canonical_view(q) {
        TypeView::Pointer(pointee) => held_record(ast, pointee),
        _ => None,
    }
}

/// True if `cls` has a destructor defined in this translation unit (a body or
/// defaulted, in the class or out of line) that will invoke subobject destructors.
/// WP-217 fix round 1 (review MF-1): the destructor's definition is read through Kiln's
/// redeclaration chain, so `H::~H() {}` or `H::~H() = default;` written after the class
/// counts as the in-class forms do (the pimpl idiom).
fn class_destroys_subobjects(ast: &Ast, cls: DeclId) -> bool {
    let defines = |d: DeclId| {
        ast.decls.function(d).is_some_and(|f| {
            !f.spec.is_deleted() && (f.body.is_some() || f.spec.defaulted() != Defaulted::No)
        })
    };
    ast.decls.members(cls).any(|m| {
        ast.decls.get(m).kind() == DeclKind::CXXDestructor && ast.redecls_of(m).any(defines)
    })
}

/// What [`class_emission`] records for a class.
enum ClassRecord {
    /// The class's key, in `defined`.
    Defined(Digest),
    /// The class as a virtual declared-only member of its primary template's unit.
    Member(DeclaredOnlyMember),
}

/// The record of a class's own symbols (its vtable group: vtable, VTT, construction
/// vtables and, with RTTI, typeinfo), which no function or variable record carries
/// (re-check c's WA-2: a dynamic class template under `extern template struct
/// TM<int>;` whose vtable only the library with the explicit instantiation definition
/// emits). It is Kiln's answer, `vtable_emission` (WP-3867; WP-295 D-B, ledger row 43),
/// on first declaration `d`:
/// - `Elsewhere(ExplicitInstDeclaration)`: the class is a declared-only member of its
///   primary template's unit with `is_virtual: true`, so the template stays (S2) unless
///   some plan translation unit records the class `defined`;
/// - `Always(WeakOdr)` (an explicit instantiation definition): its key is `defined`;
/// - `Unknown(…)`: the extract fails (`unit_unknown: kiln/emission`);
/// - anything else, a class with no vtable included: no record. A vtable whose key
///   function is defined elsewhere is held through that function's own declared-only
///   record.
///
/// A class whose vtable is elsewhere that has no key, or whose unit has none, fails the
/// extract rather than drop the record; a keyless class under an explicit instantiation
/// definition records nothing (dropping a `defined` record can only hold more).
fn class_emission(
    ast: &Ast,
    keys: &mut Keys<'_>,
    d: DeclId,
) -> Result<Option<ClassRecord>, String> {
    let declaration = match ast.vtable_emission(d, EmissionOpts::default()) {
        Emission::Elsewhere(Elsewhere::ExplicitInstDeclaration) => true,
        Emission::Always(Always::WeakOdr) => false,
        Emission::Unknown(why) => {
            return Err(format!(
                "unit_unknown: kiln/emission: {why:?}: Kiln cannot say where the vtable of {} \
                 under --from is emitted (`09` §4 S2; ledger row 43)",
                slip_digest::display_name(ast, d)
            ));
        }
        _ => return Ok(None),
    };
    let no_key = |what: &str| {
        format!(
            "unit_unknown: class_key: {} under --from is explicitly instantiated, and {what}, \
             so whether its vtable is provided cannot be recorded (`09` §4 S2; ledger row 43)",
            slip_digest::display_name(ast, d)
        )
    };
    let e = keys.entity(d);
    if !declaration {
        // A `defined` record only cancels: without one the class's unit is held at
        // most more, never less. A keyless class (a keyless template's explicit
        // instantiation definition, whose unit the unkeyed-unit refusal keeps whole)
        // records nothing.
        return Ok(keys.key_id(e).ok().map(ClassRecord::Defined));
    }
    let key = keys.key_id(e).map_err(|_| no_key("it has no unit key"))?;
    let unit = keys
        .key_id(namespace_scope_unit(ast, keys, d))
        .map_err(|_| no_key("its unit has no unit key"))?;
    if unit == key {
        return Err(no_key("it is its own unit"));
    }
    Ok(Some(ClassRecord::Member(DeclaredOnlyMember {
        member: key,
        unit,
        is_virtual: true,
        name: slip_digest::display_name(ast, e),
    })))
}

/// WP-295 D-B (a): function `d` is an implicit instantiation of a function template or
/// a member of an implicit instantiation, which every translation unit using it emits
/// from its pattern's body (Kiln's `fn_emission`:
/// `OnUse(ImplicitInstantiation)`, WP-3867), and that body is in a file this plan
/// rewrites, so the definition moves with the declaration and the caller records
/// nothing for it (neither defined nor declared only; W-5). `Elsewhere(…)` (an explicit
/// instantiation declaration governs it, or the pattern has no body) and the other
/// answers are `false`: [`is_func_defined_here`] decides, as before. `Unknown(…)` fails the extract
/// (`unit_unknown: kiln/emission`). A function not instantiated from a pattern is not
/// asked.
fn emitted_where_used(
    ast: &Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    file_cache: &mut FileCache<'_>,
    d: DeclId,
) -> Result<bool, String> {
    let first = ast.first(d);
    if ast.instantiated_from(first).is_none() {
        return Ok(false);
    }
    match ast.fn_emission(d, EmissionOpts::default()) {
        Emission::OnUse(OnUse::ImplicitInstantiation) => {
            // The pattern's definition: Kiln's `Ast::function_pattern` (clang's
            // `getTemplateInstantiationPattern`) and `Ast::definition`. With none, the
            // old rule decides (`is_func_defined_here`), on the side that stays.
            let Some(body) = ast.definition(ast.function_pattern(first)) else {
                return Ok(false);
            };
            Ok(file_cache
                .expansion_file(sm, ast.decls.get(body).loc())
                .is_some_and(|(_, class)| class != FileClass::ReadOnly))
        }
        Emission::Unknown(why) => Err(format!(
            "unit_unknown: kiln/emission: {why:?}: Kiln cannot say where the definition of \
             {} under --from is emitted (`09` §4 S2; ledger row 43)",
            slip_digest::display_name(ast, d)
        )),
        _ => Ok(false),
    }
}

/// Function `d` carries GNU `gnu_inline` on any of its declarations (Kiln's
/// `AttrKind::GNU_INLINE`; re-check c's WA-4). Its definition here is not externally
/// visible, so a use needs the symbol from elsewhere; until Kiln's `fn_emission`
/// (WP-3867) answers `Elsewhere(GnuInline)` the extract refuses.
fn has_gnu_inline(ast: &Ast, d: DeclId) -> bool {
    ast.redecls_of(d).any(|r| {
        ast.lists
            .iter::<AttrId>(ast.attrs.of_decl(r))
            .any(|a| ast.attrs.get(a).kind == AttrKind::GNU_INLINE)
    })
}

/// Function `d` defines its entity here, or needs no definition from elsewhere (S2's
/// question, `09` §4 S2). WP-217 (audit row 17): the body case is Kiln's record,
/// `Ast::definition` (set where a function's body is). The rest is S2 policy, not
/// definition-ness, because Kiln's `Ast::definition` does not record them (WP-217
/// found Kiln and [basic.def]/2 disagree on each on the fixtures): a deleted function
/// and one defaulted on this declaration are definitions ([dcl.fct.def.delete],
/// [dcl.fct.def.default]) that Kiln does not mark; a pure virtual function with no body
/// is no definition ([class.abstract]/2) and needs none. That arm is a stand-in
/// (ledger row 43), removed by Kiln's emission query (WP-3867).
///
/// WP-217 fix round 2 (re-check b's WA-1): a body here is not a definition emitted
/// here when an explicit instantiation declaration governs the function
/// ([temp.explicit]/11: `extern template struct TM<int>;` or `extern template int
/// TM<int>::h();` over a member defined in its class). Its definition is emitted by the
/// translation unit with the explicit instantiation definition, a library this plan may
/// not rebuild, so the function is declared only here, as an out-of-class member
/// definition or a static data member already is. The governing kind is Kiln's record,
/// [`governing_explicit_inst`]. A function not user-provided (defaulted on its first
/// declaration) is emitted with every use whatever governs it (clang's
/// `basicGVALinkageForFunction`), so it keeps the policy arm.
fn is_func_defined_here(ast: &Ast, d: DeclId) -> Result<bool, String> {
    let Some(f) = ast.decls.function(d) else { return Ok(ast.definition(d) == Some(d)) };
    if f.spec.is_deleted() || f.spec.is_pure() {
        return Ok(true);
    }
    let first = ast.first(d);
    if ast.decls.function(first).is_some_and(|f| f.spec.defaulted() != Defaulted::No) {
        return Ok(true);
    }
    let here = ast.definition(d) == Some(d) || f.spec.defaulted() != Defaulted::No;
    if !here {
        return Ok(false);
    }
    let governing = governing_explicit_inst(ast, d)?;
    Ok(governing != Some(SpecKind::ExplicitInstantiationDeclaration))
}

/// The explicit instantiation kind that governs function `d`, from Kiln
/// (`Ast::governing_explicit_inst_kind`: its own, else its innermost explicitly
/// instantiated enclosing class's; `None` when implicit, an explicit specialization, a
/// friend, or excluded by `exclude_from_explicit_instantiation`). The accessor reads
/// `d`'s template link. A function Kiln records as instantiated from a pattern
/// (`Ast::instantiated_from`) with no template link on its first declaration is a
/// shape it does not answer for (it says "implicit" without looking at the enclosing
/// classes), so the extract refuses (`kiln/explicit-inst`) rather than derive it.
fn governing_explicit_inst(ast: &Ast, d: DeclId) -> Result<Option<SpecKind>, String> {
    let first = ast.first(d);
    let linked = matches!(
        ast.templ_link(first).get(),
        Some((TemplLinkKind::Specialization | TemplLinkKind::MemberOfSpecialization, _))
    );
    explicit_inst_answer(linked, ast.instantiated_from(first).is_some(), || {
        ast.governing_explicit_inst_kind(d)
    })
    .map_err(|()| {
        format!(
            "unit_unknown: kiln/explicit-inst: {} under --from is defined here and \
             instantiated from a pattern, and Kiln's record of the explicit instantiation \
             that governs it does not answer for it (no template link), so whether this \
             translation unit emits its definition is unknown (`09` §4 S2; WP-217 fix round 2)",
            slip_digest::display_name(ast, d)
        )
    })
}

/// [`governing_explicit_inst`]'s decision: `linked` (`d`'s first declaration has a
/// specialization or member-of-specialization link) and `instantiated` (Kiln records a
/// pattern for it). Unlinked and instantiated is the shape the accessor does not
/// answer for: `Err`.
fn explicit_inst_answer(
    linked: bool,
    instantiated: bool,
    kind: impl FnOnce() -> Option<SpecKind>,
) -> Result<Option<SpecKind>, ()> {
    if !linked && instantiated {
        return Err(());
    }
    Ok(kind())
}

/// WP-175 FR9 item 8: `d` is the pattern of a namespace-scope function template or
/// variable template (not a member's, not a hidden friend's), whose template is its own
/// namespace-scope unit.
fn is_namespace_template_pattern(ast: &Ast, keys: &Keys<'_>, d: DeclId) -> bool {
    if !matches!(ast.decls.get(d).kind(), DeclKind::Function | DeclKind::Var) {
        return false;
    }
    let t = keys.entity(d);
    if !matches!(ast.decls.get(t).kind(), DeclKind::FunctionTemplate | DeclKind::VarTemplate) {
        return false;
    }
    if ast.decls.get(d).misc().friend() != FriendKind::None
        || hidden_friend_template_class(ast, t).is_some()
    {
        return false;
    }
    namespace_scope_unit(ast, keys, d) == t
}

/// True iff `d` is a hidden friend function declared only inside a class
/// (`FriendKind::Undeclared` on `d` and every redeclaration of `e`, with a
/// class lexical context; `09` §4 S4, WA5).
fn is_hidden_friend(ast: &Ast, d: DeclId, e: DeclId) -> bool {
    if ast.decls.get(d).misc().friend() != FriendKind::Undeclared {
        return false;
    }
    let Some(lex) = ast.decls.lexical_ctx(d) else {
        return false;
    };
    if ast.decls.record(lex).is_none() {
        return false;
    }
    ast.redecls_of(e).all(|x| ast.decls.get(x).misc().friend() == FriendKind::Undeclared)
}

/// For a function template `t` declared only by friend declarations (every
/// redeclaration, or its pattern, `FriendKind::Undeclared`) in a class, that class.
fn hidden_friend_template_class(ast: &Ast, t: DeclId) -> Option<DeclId> {
    if ast.decls.get(t).kind() != DeclKind::FunctionTemplate {
        return None;
    }
    let friend_of = |x: DeclId| {
        let undeclared = |y: DeclId| ast.decls.get(y).misc().friend() == FriendKind::Undeclared;
        let pattern = ast.template_info(x).and_then(|i| i.pattern);
        undeclared(x) || pattern.is_some_and(undeclared)
    };
    if !ast.redecls_of(t).all(friend_of) {
        return None;
    }
    let lexical_record =
        |x: DeclId| ast.decls.lexical_ctx(x).filter(|&c| ast.decls.record(c).is_some());
    let pattern = ast.template_info(t).and_then(|i| i.pattern);
    lexical_record(t).or_else(|| pattern.and_then(lexical_record))
}

/// Slip's copy of Kiln's `Sema::is_var_definition` ([basic.def]/2; `pub(crate)` in
/// Kiln, so out of Slip's reach), also treating `extern template` explicit
/// instantiation declarations as non-defining declarations (WA3). It mirrors
/// `slip_digest/src/units.rs` `is_var_definition`. A stand-in (ledger rows 43 and
/// 56): Kiln's `Ast::definition` records no variable's definition (it is set at a
/// function's body and a class's or enumeration's `{`), so it cannot replace this;
/// WP-217 found the two disagree on every variable of the fixtures. Kiln's predicate
/// also has [depr.static.constexpr] (an out-of-class redeclaration of an in-class
/// `constexpr` static data member is no definition), which this copy lacks.
pub(super) fn is_var_definition(ast: &Ast, d: DeclId) -> bool {
    if ast.governing_explicit_inst_kind(d) == Some(SpecKind::ExplicitInstantiationDeclaration) {
        return false;
    }
    let Some(v) = ast.decls.var(d) else { return false };
    let in_class = ast.decls.lexical_ctx(d).is_some_and(|c| ast.decls.record(c).is_some());
    if in_class {
        return v.spec.is_inline();
    }
    if ast.is_member_spec_declaration(d) {
        return false;
    }
    let is_extern = (ast.decls.is_single_line_linkage(d) || v.spec.storage() == VarStorage::Extern)
        && !ast.has_own_selectany(d);
    v.init.is_some() || !is_extern
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-217 fix round 2: a function Kiln records as instantiated from a pattern with
    /// no template link on its first declaration is a shape Kiln's
    /// `governing_explicit_inst_kind` does not answer for, so the extract refuses
    /// (`kiln/explicit-inst`) without asking it; a linked or non-instantiated function
    /// takes Kiln's answer as it is.
    #[test]
    fn explicit_inst_refuses_where_kiln_does_not_answer() {
        let eid = Some(SpecKind::ExplicitInstantiationDeclaration);
        assert_eq!(explicit_inst_answer(false, true, || unreachable!("not asked")), Err(()));
        assert_eq!(explicit_inst_answer(true, true, || eid), Ok(eid));
        assert_eq!(explicit_inst_answer(true, false, || eid), Ok(eid));
        assert_eq!(explicit_inst_answer(false, false, || None), Ok(None));
    }
}
