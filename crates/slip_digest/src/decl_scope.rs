//! The payload records of scopes and of the declarations that declare no
//! name, and the cold maps of declarations (`spec/digest-kinds.md` §5.6
//! to §5.8).
//!
//! Each function writes one `record T` of §5.6 for the declaration `d`,
//! read as §2.3 says; `cold` writes the rows of `ColdDeclData` (§5.7).
//! §5.8 (the redeclaration and lookup tables) writes nothing: every row
//! is `out`. `ScopeData` `aux-lang` is written in the
//! stream of each function and variable (`decl_func::linkage`).
//!
//! Which declaration each cold map is read from is that of Kiln's own
//! readers and writers (`spec/landed/digest-kinds/WP-033.md`): the
//! declaration the walk reads, the first declaration, or the first
//! declaration of the chain that has an entry.

use slip_kiln::kiln::ast::decl::{
    ColdDeclData, DeclKind, FriendKind, FriendTarget, NamespaceData, StaticAssertData,
};
use slip_kiln::kiln::ast::fp::FpOverride;
use slip_kiln::kiln::ast::slot::ColdMap;
use slip_kiln::kiln::ast::{DeclId, StmtId};

use crate::Cause;
use crate::keys::{Role, info};
use crate::stream::{FlagWord, Stream};
use crate::tables::friend_target;
use crate::walk::Walk;

/// `NamespaceData` `flags` holds a bit no row names.
const NAMESPACE_FLAGS: Cause = Cause::Unaccounted("NamespaceData/flags");
/// A `Namespace` with no `NamespaceData`.
const NAMESPACE_MISSING: Cause = Cause::Unaccounted("NamespaceData/missing");
/// A `StaticAssert` or `ConstevalBlock` with no `StaticAssertData`.
const STATIC_ASSERT_MISSING: Cause = Cause::Unaccounted("StaticAssertData/missing");
/// A `FileScopeAsm` with no string.
const ASM_MISSING: Cause = Cause::Unaccounted("DeclNode/FileScopeAsm.data");
/// The implicit variable of a file-scope compound literal (§5.7).
const COMPOUND_LITERAL: Cause = Cause::Unsupported("ColdDeclData/compound_literal");
/// How far a chain of contexts is followed (an AST is far shallower).
const CTX_LIMIT: u32 = 4096;

/// enum `FriendTarget` of the `Friend` `d`: the befriended declaration as
/// a `ref`, or the befriended type. `Type.owned_tag` is `out`.
pub(crate) fn friend_target(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    if ast.decls.get(d).kind() != DeclKind::Friend {
        // `DeclArena::friend_target` panics on another kind.
        s.uv(0).indeterminate(Cause::Unaccounted("FriendTarget/kind"));
        return;
    }
    let target = slip_kiln::written::friend_target(ast, d);
    s.tag(friend_target::row(&target));
    match target {
        FriendTarget::Decl(x) => w.write_ref(s, x),
        FriendTarget::Type { ty, owned_tag: _ } => w.write_type(s, ty),
    }
    crate::own_spelling::friend_name(w, s, d, target);
}

/// `NamespaceData` of the namespace `d`: `flags-inline` as one bit, set
/// if any declaration of the namespace says `inline` (a reopening need
/// not repeat it, [namespace.def]/5). `redecl` and `members` are `out`,
/// `flags-anonymous` is `keyed`.
pub(crate) fn namespace_data(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let mut inline = false;
    let mut found = false;
    for x in w.redecls(ast.first(d)) {
        let Some(&NamespaceData { redecl: _, members: _, flags }) = ast.decls.namespace(x) else {
            continue;
        };
        found = true;
        if flags & !(NamespaceData::INLINE | NamespaceData::ANONYMOUS) != 0 {
            s.indeterminate(NAMESPACE_FLAGS);
        }
        inline |= flags & NamespaceData::INLINE != 0;
    }
    if !found {
        s.indeterminate(NAMESPACE_MISSING);
    }
    s.flags(FlagWord::new().bit(inline));
}

/// `StaticAssertData` of `d`: `cond` and `message` as children.
pub(crate) fn static_assert_data(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let Some(&StaticAssertData { cond, message }) = w.ast.decls.static_assert(d) else {
        s.uv(0).indeterminate(STATIC_ASSERT_MISSING);
        return;
    };
    // The condition's value is not stored: what it reads of a name is
    // read by value (digest §9).
    w.by_value += 1;
    crate::expr::child(w, s, cond);
    w.by_value -= 1;
    crate::expr::child_opt(w, s, message);
}

/// `FileScopeAsm.data`: the string literal, a `child`.
pub(crate) fn file_scope_asm(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    match w.ast.file_scope_asm_string(d) {
        Some(e) => crate::expr::child(w, s, e),
        None => {
            s.uv(0).indeterminate(ASM_MISSING);
        }
    }
}

/// `ColdDeclData` `contracts` of `d`: `child*`, in order (Kiln's
/// `Ast::function_contracts`).
pub(crate) fn contracts(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let stmts: Vec<StmtId> = ast
        .function_contracts(d)
        .map(|l| ast.lists.iter::<StmtId>(l).collect())
        .unwrap_or_default();
    s.count(stmts.len());
    for st in stmts {
        crate::stmt::child(w, s, st);
    }
}

/// The rows of `ColdDeclData` (§5.7) for the declaration `d` the walk
/// reads, in table order. An absent entry writes the empty form of the
/// row's encoding; `out`, `demand` and `keyed` rows write nothing.
pub(crate) fn cold(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let first = ast.first(d);
    // The chain of `d`'s declarations, the first first (§2.3).
    let mut chain = w.redecls(first);
    chain.reverse();
    // lexical_ctx: ref? (rule under the table).
    lexical(w, s, d);
    // Fast path when no declaration in the chain holds any cold-map row
    // (90%+ of declarations, WP-210): skips 17 `ColdMap` lookups and writes
    // the exact empty row bytes in one `s.raw` call.
    if ast.decls.cold.init_fp.is_empty()
        && ast.decls.cold.contracts.is_empty()
        && ast.decls.get(d).kind() != DeclKind::CXXConstructor
        && ((w.decl_flags_of(d) | w.decl_flags_of(first)) & crate::walk::DECL_COLD) == 0
        && chain.iter().all(|&x| (w.decl_flags_of(x) & crate::walk::DECL_COLD) == 0)
    {
        // Debug builds: the slow path writes the same (WP-210 fix round
        // 2, SF-D), so a cold map missing from the presence lists
        // (`walk::build_decl_presence`) fails every fixture that has a
        // row of it. With every row empty, the slow path writes empty
        // forms only and changes nothing in the walk.
        #[cfg(debug_assertions)]
        {
            let (mut quick, mut slow) = (Stream::scratch(), Stream::scratch());
            cold_empty(w, &mut quick, d);
            cold_rows(w, &mut slow, d, &chain);
            crate::walk::same_as_slow("decl_scope::cold", &quick, &slow);
        }
        cold_empty(w, s, d);
        return;
    }
    cold_rows(w, s, d, &chain);
}

/// [`cold`]'s rows when no declaration of the chain holds a row of a
/// cold map: their empty forms, and `init_fp`.
fn cold_empty(w: &Walk<'_>, s: &mut Stream, d: DeclId) {
    if w.ast.decls.param(d).is_none() {
        s.raw(&[0u8; 17]);
        return;
    }
    s.raw(&[0u8; 16]);
    match init_fp(w, d) {
        Some(o) => {
            s.opt(true);
            crate::fp::fp_override(s, o);
        }
        None => {
            s.opt(false);
        }
    }
}

/// [`cold`]'s rows after `lexical_ctx`, each read from its map: the slow
/// path, and the only one for a declaration that holds a row.
#[allow(clippy::too_many_lines, reason = "one block per row of §5.7 ColdDeclData")]
#[allow(
    clippy::many_single_char_names,
    reason = "the names of digest-kinds: s stream, d declaration, e entity, n node, q type"
)]
fn cold_rows(w: &mut Walk<'_>, s: &mut Stream, d: DeclId, chain: &[DeclId]) {
    let ast = w.ast;
    let ColdDeclData {
        lexical_ctx: _,
        begin_loc: _,
        delete_message,
        explicit_expr,
        ctor_inits: _,
        overrides,
        friends: _,
        key_function: _,
        dtor_delete: _,
        dtor_delete_this: _,
        record_pack: _,
        contracts: _,
        // `demand` (§11.1, property 9).
        eval_loops: _,
        asm_label,
        alignment,
        deprecation,
        injection_point: _,
        declarator_end: _,
        builtin_id: _,
        gnu_lib_twin,
        lib_builtin: _,
        typedef_for_anon: _,
        decomp_bindings,
        binding_decomp: _,
        binding_expr,
        binding_var,
        ctor_shadow_nominated,
        inheriting_ctor: _,
        inherited_ctor: _,
        hidden_shadow,
        conversion_spec_target: _,
        compound_literal,
        init_fp: _,
        // `out` (§5.7): the shadows and the using-declaration are units
        // of their own; the maps relate them in introduction order.
        using_shadows: _,
        shadow_using: _,
        // `keyed` (§10.4): the parent of a closure's key (`local.rs`).
        closure_owner: _,
        // `out` (§5.7, Kiln WP-5134): the pattern friend identity relation
        // and its inverse. Neither is written directly into a stream.
        pattern_friend_key: _,
        pattern_friend_keyed: _,
        // `out` (§5.7): what code generation reads of it is the row
        // `enclosing` (§1.7).
        written_ns: _,
        // `out` (§5.7): the shadow a using-declaration's lookup found when
        // it named one (Kiln WP-3401); what the declaration names is its
        // target, held by the shadows' units.
        shadow_named: _,
        // `out` (§5.7): a friend's written form (Kiln WP-3164).
        friend_form: _,
        // `out` (§5.7, WP-136): read by `units::in_failed_substitution`
        // and `units::invalid_cause` to classify silent substitution
        // failures (`DeclFlags::INVALID`); never written into a stream.
        subst_failed: _,
        // `unsupported` (§5.7, WP-156 reads it; Kiln WP-3640): not read
        // here (parity with the old pin, which did not keep expressions
        // around a deduced placeholder).
        written_decl_type: _,
        // `unsupported` (§5.7, WP-126 / WP-156 read it; Kiln WP-3690,
        // WP-3721): not read here (parity with the old pin).
        decl_qualifier: _,
        // `out` (§5.7, Kiln WP-3732): token locations of `FriendForm::specs`.
        friend_spec_locs: _,
        // `out` (§5.7, Kiln WP-4003): how a friend's name was
        // looked up and what it bound; the friend declaration's chain and
        // target are the facts (parity with the old pin).
        friend_bindings: _,
        // `out` (§5.7, Kiln WP-4003): the using-declarations along a
        // dependent friend template-id's candidates, parallel to
        // `FriendForm::found` (parity with the old pin).
        friend_spec_using_candidates: _,
    } = &ast.decls.cold;
    let e = w.entity(d);
    // begin_loc: out.
    // delete_message, explicit_expr: child?, from the first declaration
    // of the chain that has one (Kiln puts the first on `f` and its first
    // declaration, the second on the in-class declaration).
    let x = from_chain(delete_message, chain);
    crate::expr::child_opt(w, s, x);
    let x = from_chain(explicit_expr, chain);
    crate::expr::child_opt(w, s, x);
    // ctor_inits: record CtorInit*, on the definition; in `definition`
    // for the definition class (§11.9), its empty form here.
    let definition_class = crate::demand::definition_class(w, e);
    if definition_class {
        s.count(0);
    } else {
        crate::decl_class::ctor_inits(w, s, d);
    }
    // overrides: ref*sorted, from the first declaration.
    let list = overrides.get(ast.first(d)).copied();
    let ids: Vec<DeclId> = list.map(|l| ast.lists.iter::<DeclId>(l).collect()).unwrap_or_default();
    w.write_refs_sorted(s, &ids);
    // friends: key*sorted, of the class definition; key_function,
    // dtor_delete, dtor_delete_this: demand; record_pack: uv?, of the
    // class definition. `friends` and `record_pack` are in `definition`
    // for the definition class (§11.9), their empty forms here.
    if definition_class {
        s.count(0);
        s.opt(false);
    } else {
        class_definition(w, s, d);
    }
    // contracts: child*, in order (Kiln's `Ast::function_contracts`). In
    // `definition` for the definition class (§11.9): Kiln installs an
    // instantiation's contracts with its definition
    // (`install_instantiated_contracts`, `kiln_sema/src/contracts.rs:681`);
    // their empty form here.
    if definition_class {
        s.count(0);
    } else {
        contracts(w, s, d);
    }
    // asm_label: string?, on the first declaration.
    match from_chain(asm_label, chain) {
        Some(l) => {
            s.opt(true);
            crate::value::string(w, s, l);
        }
        None => {
            s.opt(false);
        }
    }
    // alignment: child?.
    let x = from_chain(alignment, chain);
    crate::expr::child_opt(w, s, x);
    // deprecation: string? (no site in Kiln fills it).
    match from_chain(deprecation, chain) {
        Some(l) => {
            s.opt(true);
            crate::value::string(w, s, l);
        }
        None => {
            s.opt(false);
        }
    }
    // injection_point, declarator_end: out. builtin_id: demand.
    // gnu_lib_twin: bool, on the first declaration.
    s.bool(from_chain(gnu_lib_twin, chain).is_some());
    // lib_builtin: demand. typedef_for_anon: keyed.
    // decomp_bindings: key* at namespace scope, decl* in a block.
    let bindings: Vec<DeclId> =
        decomp_bindings.get(d).map(|&l| ast.lists.iter::<DeclId>(l).collect()).unwrap_or_default();
    s.count(bindings.len());
    let local = w.is_local(d);
    for b in bindings {
        if local {
            crate::local::write_decl(w, s, b);
        } else {
            w.write_key(s, b);
        }
    }
    // binding_decomp: out.
    // binding_expr: child?.
    let x = binding_expr.get(d).copied();
    crate::expr::child_opt(w, s, x);
    // binding_var: decl?.
    match binding_var.get(d) {
        Some(&v) => {
            s.opt(true);
            crate::local::write_decl(w, s, v);
        }
        None => {
            s.opt(false);
        }
    }
    // ctor_shadow_nominated: ref.
    let x = ctor_shadow_nominated.get(d).copied();
    w.write_ref_opt(s, x);
    // inheriting_ctor, inherited_ctor: demand.
    // hidden_shadow: ref.
    let x = hidden_shadow.get(d).copied();
    w.write_ref_opt(s, x);
    // conversion_spec_target: out.
    // compound_literal: unsupported.
    if compound_literal.contains(d) {
        s.indeterminate(COMPOUND_LITERAL);
    }
    // init_fp: record FpOverride?.
    match init_fp(w, d) {
        Some(o) => {
            s.opt(true);
            crate::fp::fp_override(s, o);
        }
        None => {
            s.opt(false);
        }
    }
}

/// The value of the first declaration of `chain` that has an entry in
/// `map`.
/// `ColdDeclData` `friends` (key*sorted) and `record_pack` (uv?) of the
/// class definition `d`: in the own unit, or, for the definition class
/// (§11.9), in the resolved unit `definition`
/// (`decl_class::record_definition`).
pub(crate) fn class_definition(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let cold = &ast.decls.cold;
    let list = cold.friends.get(d).copied();
    let ids: Vec<DeclId> = list.map(|l| ast.lists.iter::<DeclId>(l).collect()).unwrap_or_default();
    write_keys_sorted(w, s, &ids);
    match cold.record_pack.get(d) {
        Some(&n) => {
            s.opt(true).uv(u64::from(n));
        }
        None => {
            s.opt(false);
        }
    }
}

fn from_chain<V: Copy>(map: &ColdMap<DeclId, V>, chain: &[DeclId]) -> Option<V> {
    chain.iter().find_map(|&x| map.get(x).copied())
}

/// `key*sorted`: each key encoded alone, sorted by its bytes, duplicates
/// removed.
fn write_keys_sorted(w: &mut Walk<'_>, s: &mut Stream, ds: &[DeclId]) {
    if ds.is_empty() {
        s.count(0);
        return;
    }
    let mut encoded: Vec<Vec<u8>> = Vec::with_capacity(ds.len());
    for &d in ds {
        let mut one = Stream::new();
        w.write_key(&mut one, d);
        s.absorb_stream(&one);
        encoded.push(one.as_bytes().to_vec());
    }
    encoded.sort();
    encoded.dedup();
    s.count(encoded.len());
    for e in &encoded {
        s.raw(e);
    }
}

/// `lexical_ctx` (rule under §5.7's table), `ref*sorted`: the scope a
/// declaration was written in, the nearest non-transparent context around
/// it, for each declaration written outside the entity's semantic
/// context; `Ref::none` for the global namespace, which has no key. With
/// a definition the declaration is `d`, the one the walk reads, and the
/// row holds at most one scope. Without one, every declaration of the
/// entity counts and the scopes are sorted, so that the row does not
/// depend on which declaration came first (digest §2.1): `void f();
/// struct C { friend void f(); };` and its reverse are equal, and so are
/// two classes befriending `f` in either order. A class declaration made
/// by a friend declaration does not count (`friend struct H;` declares
/// `H` only when no `H` is found). For an entity of the definition class
/// (§11.9), defined only on use, every declaration counts but a
/// definition that is not the first declaration: the use made it, and
/// the row does not move with a use (`demand/_/lexical-ctx-*`).
pub(crate) fn lexical(w: &mut Walk<'_>, s: &mut Stream, d: DeclId) {
    let ast = w.ast;
    let first = ast.first(d);
    let definition = crate::units::defining_decl(w, first);
    let decls = if crate::demand::definition_class(w, w.entity(d)) {
        // Defined only on use (§11.9): a definition that is not the first
        // declaration is the instantiation the use made (Kiln puts a
        // static data member's at namespace scope); the row reads the
        // declarations the class gave, which no use changes.
        let mut all = w.redecls(first);
        all.retain(|&x| definition != Some(x) || x == first);
        all
    } else if definition.is_some() {
        crate::units::SmallDecls::one(d)
    } else {
        w.redecls(first)
    };
    let mut encoded: Vec<Vec<u8>> = Vec::new();
    for x in decls {
        // A class declaration a friend declaration made (`friend struct
        // H;` finding no `H`): Kiln makes it only when no declaration is
        // found, so it would make the row depend on the order.
        let n = ast.decls.get(x);
        if ast.decls.record(x).is_some() && n.misc().friend() != FriendKind::None {
            continue;
        }
        // Fast path (WP-210): when `x` has no `lexical_ctx` override, is not
        // a local extern, and its direct `ctx()` is already a non-transparent
        // scope (`Entity | Content | Root`), `written_scope == semantic_scope`.
        if (w.decl_flags_of(x) & crate::walk::DECL_COLD) == 0
            && !w.is_local_extern(x)
            && n.ctx().is_none_or(|c| {
                matches!(
                    info(ast.decls.get(c).kind()).role,
                    Role::Entity(_) | Role::Content(_) | Role::Root
                )
            })
        {
            // Debug builds: the slow path's test (WP-210 fix round 2,
            // SF-D). Every fixture runs under it.
            #[cfg(debug_assertions)]
            assert_eq!(
                written_scope(w, x),
                semantic_scope(w, x),
                "walk/fast-path: decl_scope::lexical of {x:?}: the fast path skips a written scope"
            );
            continue;
        }
        let written = written_scope(w, x);
        if written != semantic_scope(w, x) {
            let mut one = Stream::new();
            // WP-209 (`spec/digest.md` §3.4): when the lexical scope is a
            // namespace (outside probe writing and numbering mode), write it
            // in the same view (mapped or unmapped) as the entity's semantic
            // parent chain (or §3.4's C-linkage membership view) rather than
            // the namespace's own view.
            match written {
                Some(scope)
                    if ast.decls.get(scope).kind() == DeclKind::Namespace
                        && w.ns_rules()
                        && w.probe == 0
                        && !crate::local::numbering_mode(w) =>
                {
                    if let Some((view, cause)) = w.key_namespace_view(x) {
                        w.write_ns_in_view(&mut one, scope, view, cause);
                    } else {
                        debug_assert!(
                            false,
                            "lexical_ctx: namespace scope {scope:?} has no key_namespace_view for {x:?}"
                        );
                        w.write_ref(&mut one, scope);
                        one.indeterminate(Cause::Unaccounted("lexical-ctx/no-view"));
                    }
                }
                _ => w.write_ref_opt(&mut one, written),
            }
            s.absorb_stream(&one);
            encoded.push(one.as_bytes().to_vec());
        }
    }
    encoded.sort();
    encoded.dedup();
    s.count(encoded.len());
    for e in &encoded {
        s.raw(e);
    }
}

/// The entity of the nearest context that lexically encloses `d` and is
/// not transparent (§5.2), `None` for the translation unit.
fn written_scope(w: &Walk<'_>, d: DeclId) -> Option<DeclId> {
    let ast = w.ast;
    let mut c = ast.decls.lexical_ctx(d);
    for _ in 0..CTX_LIMIT {
        let x = c?;
        match info(ast.decls.get(x).kind()).role {
            Role::Entity(_) | Role::Content(_) => return Some(w.entity(x)),
            Role::Root => return None,
            Role::Transparent
            | Role::Nothing
            | Role::Local
            | Role::InParent
            | Role::Unsupported(_) => c = ast.decls.lexical_ctx(x),
        }
    }
    None
}

/// The entity of `d`'s semantic context, through transparent scopes:
/// for a block-scope function or `extern` variable the innermost
/// enclosing namespace (§2.4, [basic.link]/7), `None` for the global
/// namespace.
fn semantic_scope(w: &Walk<'_>, d: DeclId) -> Option<DeclId> {
    let ast = w.ast;
    let local_extern = w.is_local_extern(d);
    let mut c = ast.decls.get(d).ctx();
    for _ in 0..CTX_LIMIT {
        let x = c?;
        let role = info(ast.decls.get(x).kind()).role;
        let stop = match role {
            Role::Root => return None,
            Role::Entity(_) | Role::Content(_) => {
                !local_extern || ast.decls.get(x).kind() == DeclKind::Namespace
            }
            Role::Transparent
            | Role::Nothing
            | Role::Local
            | Role::InParent
            | Role::Unsupported(_) => false,
        };
        if stop {
            return Some(w.entity(x));
        }
        c = ast.decls.get(x).ctx();
    }
    None
}

/// `init_fp` of `d`, absent when it is the command line's: for a
/// parameter, that of the declaration whose default argument the
/// parameter's stream writes (Kiln's `Ast::default_arg_fp`), none for a
/// parameter of an instantiated function, whose default argument is a
/// derived unit's (§11.4); else Kiln's `Ast::init_fp`, which reads the
/// chain and, for an instantiation, its pattern.
fn init_fp(w: &Walk<'_>, d: DeclId) -> Option<FpOverride> {
    let ast = w.ast;
    let o = if ast.decls.param(d).is_some() {
        let function = ast.decls.get(d).ctx().filter(|&f| ast.decls.function(f).is_some());
        if function.is_some_and(|f| crate::templ::instantiated_declaration(w, f)) {
            return None;
        }
        ast.default_arg_fp(d)
    } else {
        ast.init_fp(d)
    };
    (o != FpOverride::NONE).then_some(o)
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::DeclId;
    use slip_kiln::kiln::ast::decl::DeclKind;

    use crate::Cause;
    use crate::decl_func::tests::{named, of_kind, with_walk};
    use crate::stream::Stream;
    use crate::walk::Walk;

    fn written(
        w: &mut Walk<'_>,
        f: impl FnOnce(&mut Walk<'_>, &mut Stream),
    ) -> (Vec<u8>, Option<Cause>) {
        let mut s = Stream::new();
        f(w, &mut s);
        (s.as_bytes().to_vec(), s.cause())
    }

    /// The bytes `lexical` writes for each declaration of `kind` named
    /// `name`, in arena order.
    fn lexical_of(src: &str, name: &str, kind: DeclKind) -> Vec<Vec<u8>> {
        with_walk(src, |w| {
            named(w, name, kind)
                .into_iter()
                .map(|d| written(w, |w, s| super::lexical(w, s, d)).0)
                .collect()
        })
    }

    const ABSENT: &[u8] = &[0];

    // §5.7 `lexical_ctx`, rule under the table: the four present cases.
    #[test]
    fn lexical_ctx_is_present_where_the_rule_says() {
        // A friend defined in the class.
        let v = lexical_of("struct X { friend void f() {} };", "f", DeclKind::Function);
        assert_ne!(v[0], ABSENT);
        // A friend only declared in the class, with no other declaration.
        let v = lexical_of("struct X { friend void f(); };", "f", DeclKind::Function);
        assert_ne!(v[0], ABSENT);
        // A function and an `extern` variable declared in a block.
        let v = lexical_of("void h() { void g(); }", "g", DeclKind::Function);
        assert_ne!(v[0], ABSENT);
        let v = lexical_of("void h() { extern int v; }", "v", DeclKind::Var);
        assert_ne!(v[0], ABSENT);
        // A member defined outside its class: the global namespace has no
        // key, `Ref::none`.
        let v = lexical_of("struct X { void m(); }; void X::m() {}", "m", DeclKind::CXXMethod);
        assert_eq!(v[0], ABSENT, "the in-class declaration");
        assert_eq!(v[1], [1, crate::refs::REF_NONE as u8], "the definition");
    }

    // §5.7 `lexical_ctx`: the equal cases.
    #[test]
    fn lexical_ctx_is_absent_through_transparent_scopes() {
        let v = lexical_of("struct X { void m() {} };", "m", DeclKind::CXXMethod);
        assert_eq!(v[0], ABSENT);
        let v = lexical_of("extern \"C\" { int c; }", "c", DeclKind::Var);
        assert_eq!(v[0], ABSENT);
        let v =
            lexical_of("namespace N { extern \"C++\" { struct S {}; } }", "S", DeclKind::CXXRecord);
        assert_eq!(v[0], ABSENT);
        let v = lexical_of("struct X { friend void f(); }; void f() {}", "f", DeclKind::Function);
        assert_eq!(v[1], ABSENT, "the definition, at namespace scope");
    }

    // §5.7 `lexical_ctx` for an entity with no definition: independent of
    // the order of its declarations (digest §2.1).
    #[test]
    fn lexical_ctx_of_an_undefined_entity_ignores_declaration_order() {
        // `ref*sorted` of the scopes of the declarations written outside
        // the semantic context: one, `C`, whichever came first.
        let a = lexical_of("void f(); struct C { friend void f(); };", "f", DeclKind::Function);
        let b = lexical_of("struct C { friend void f(); }; void f();", "f", DeclKind::Function);
        assert_eq!(a[0][0], 1);
        assert_eq!(b[0][0], 1, "the first declaration is the friend");
        // Two classes befriend `f`: both scopes, in either order.
        let c = lexical_of(
            "struct A { friend void f(); }; struct C { friend void f(); };",
            "f",
            DeclKind::Function,
        );
        assert_eq!(c[0][0], 2);
        assert_eq!(c[0], c[1], "every declaration writes the same row");
    }

    // §5.7 `lexical_ctx` of the definition class (§11.9): the definition
    // a use instantiates for a static data member, at namespace scope,
    // does not count; the row is the same with and without the use.
    #[test]
    fn lexical_ctx_of_a_member_defined_on_use() {
        let base = "template <class T> struct A { static int s; };\n\
                    template <class T> int A<T>::s = 1;\nA<int> a;\n";
        let row = |src: &str| {
            with_walk(src, |w| {
                let d = named(w, "s", DeclKind::Var)
                    .into_iter()
                    .find(|&d| crate::demand::definition_class(w, w.entity(d)))
                    .expect("A<int>::s");
                let read = crate::units::read_decl(w, w.ast.first(d));
                written(w, |w, s| super::lexical(w, s, read)).0
            })
        };
        let used = format!("{base}int y() {{ return A<int>::s; }}\n");
        assert_eq!(row(base), ABSENT);
        assert_eq!(row(&used), ABSENT);
    }

    // §5.7 `gnu_lib_twin`: a library function GCC folds as its
    // `__builtin_` twin (`kiln_sema/src/builtins.rs:349`) against one of
    // the same type that has none; the row is the only difference.
    #[test]
    fn gnu_lib_twin_is_written() {
        let src = "extern \"C\" double fabs(double);\nextern \"C\" double fabx(double);\n";
        with_walk(src, |w| {
            let twin = named(w, "fabs", DeclKind::Function)[0];
            let plain = named(w, "fabx", DeclKind::Function)[0];
            assert!(w.ast.decls.gnu_lib_twin(twin).is_some(), "the snippet's library is GCC's");
            assert!(w.ast.decls.gnu_lib_twin(plain).is_none());
            let (a, ca) = written(w, |w, s| super::cold(w, s, twin));
            let (b, cb) = written(w, |w, s| super::cold(w, s, plain));
            assert_eq!((ca, cb), (None, None));
            assert_ne!(a, b);
        });
    }

    // §5.6 `NamespaceData` `flags-inline`: set if any declaration says
    // `inline`.
    #[test]
    fn namespace_inline_is_merged_over_reopenings() {
        let src = "inline namespace N { int a; }\nnamespace N { int b; }\nnamespace M { int c; }\n";
        with_walk(src, |w| {
            let ns = named(w, "N", DeclKind::Namespace);
            assert_eq!(ns.len(), 2);
            let first = written(w, |w, s| super::namespace_data(w, s, ns[0]));
            let second = written(w, |w, s| super::namespace_data(w, s, ns[1]));
            assert_eq!(first, second);
            assert_eq!(first, (vec![1], None));
            let m = named(w, "M", DeclKind::Namespace)[0];
            assert_eq!(written(w, |w, s| super::namespace_data(w, s, m)), (vec![0], None));
        });
    }

    // `from_chain`: the first declaration of the chain with an entry.
    #[test]
    fn asm_label_is_read_from_the_first_declaration() {
        let src = "extern int x asm(\"y\");\nextern int x;\nint x = 1;\n";
        with_walk(src, |w| {
            let xs = named(w, "x", DeclKind::Var);
            let mut chain = w.redecls(w.ast.first(xs[2]));
            chain.reverse();
            assert_eq!(chain, xs);
            assert!(super::from_chain(&w.ast.decls.cold.asm_label, &chain).is_some());
            assert!(super::from_chain(&w.ast.decls.cold.asm_label, &chain[1..]).is_none());
        });
    }

    // `key*sorted`: the order of the friends is not written.
    #[test]
    fn friends_are_sorted_and_deduplicated() {
        with_walk("void f(); void g();", |w| {
            let f = named(w, "f", DeclKind::Function)[0];
            let g = named(w, "g", DeclKind::Function)[0];
            let one = written(w, |w, s| super::write_keys_sorted(w, s, &[f, g]));
            let two = written(w, |w, s| super::write_keys_sorted(w, s, &[g, f, g]));
            assert_eq!(one, two);
            assert_eq!(one.0[0], 2, "the count");
        });
    }

    // §11.9: `ctor_inits` of a constructor of the definition class is in
    // `definition`, whether or not Kiln made it: the own unit writes the
    // empty form without a cause, and `definition` the initialisers.
    #[test]
    fn ctor_inits_of_an_instantiation_is_in_definition() {
        let src = "template <class T> struct A { int a; A() : a(1) {} };\nA<int> x;\n";
        with_walk(src, |w| {
            let inst: Vec<DeclId> = of_kind(w, DeclKind::CXXConstructor)
                .into_iter()
                .filter(|&c| {
                    w.ast.member_spec_info(w.entity(c)).is_some()
                        && crate::demand::definition_class(w, w.entity(c))
                })
                .collect();
            assert!(!inst.is_empty());
            for c in inst {
                let (_, cause) = written(w, |w, s| super::cold(w, s, c));
                assert!(!matches!(cause, Some(Cause::Pending(_))), "{cause:?}");
                let e = w.entity(c);
                let def = crate::demand::defining_declaration(w, e).expect("A<int>::A() defined");
                let (rows, _) =
                    written(w, |w, s| crate::decl_func::function_definition(w, s, e, def));
                assert!(!rows.is_empty());
            }
        });
    }

    // `friend_target` on another kind does not reach Kiln's panic.
    #[test]
    fn friend_target_of_another_kind_is_unaccounted() {
        with_walk("void f();", |w| {
            let f = named(w, "f", DeclKind::Function)[0];
            let (_, cause) = written(w, |w, s| super::friend_target(w, s, f));
            assert_eq!(cause, Some(Cause::Unaccounted("FriendTarget/kind")));
        });
    }
}
