//! Destination raw fact writer (`FACT_KIND_DESTINATION`, WP-193 fix round 2).
//!
//! Records, per file, every declaration that names the destination path
//! `--to` or one of its prefixes, as this observer reads it: an opening of the
//! namespace itself (with its inline-ness in this translation unit), or
//! anything else that the prefix's last component names in the scope of its
//! parent (`09` §4 S5: the destination path and each of its prefixes must name
//! a namespace or nothing; §5.3 `inline_mismatch`, the root form).
//!
//! Read-only files are recorded too: a destination declared by a dependency
//! (`dep/acme.h`) is exactly the case the checks are for. A block-scope
//! function declaration or `extern` variable is recorded in its innermost
//! enclosing namespace, where its name enters (`spec/edits.md` `name_taken`;
//! WP-193 fix round 3, WC2).
//!
//! It also records, for each opening of `rule.from` in an owned file, what the
//! fold refuses there (WP-193 fix round 3): an opening that cannot take a
//! multi-component `--to` tail (`nested_opening`, WC3), and an object-like
//! macro named like a component of `--to` defined at the opening's name token
//! (`to_is_macro`, WC1).

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{
    DeclFlags, DeclKind, EnumData, FriendKind, NamespaceData, VarStorage,
};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::lex::Symbol;
use slip_kiln::kiln::pp::{DefEnd, DefSource, PpRecord};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::migrate::{
    DestinationDecl, DestinationFact, DestinationKind, DestinationOpening, MigrateRule,
};

use super::blocks::{opening_forbids_multi_component_tail, opening_start};
use super::members::file_span_offsets;
use super::{FileCache, NsCache, is_synthetic_or_invalid};

/// The scope a declaration is a member of, for name lookup: the namespace
/// path as written (`canonical`), whether each of its components is inline or
/// unnamed (`hidden`: its members are found in its parent too), and the path a
/// qualified name sees it under (`visible`, without the hidden components).
/// `None` for a declaration not at namespace scope.
struct Scope {
    canonical: Vec<Vec<u8>>,
    hidden: Vec<bool>,
    visible: Vec<Vec<u8>>,
}

impl Scope {
    /// Whether qualified lookup in the namespace `path` finds this scope's
    /// members: the scope is `path` itself or a namespace nested in it through
    /// inline and unnamed namespaces only.
    fn found_in(&self, path: &[Vec<u8>]) -> bool {
        self.canonical.len() >= path.len()
            && self.canonical[..path.len()] == *path
            && self.hidden[path.len()..].iter().all(|&h| h)
    }
}

fn scope_of(ast: &Ast, start: Option<DeclId>) -> Option<Scope> {
    let mut canonical: Vec<Vec<u8>> = Vec::new();
    let mut hidden: Vec<bool> = Vec::new();
    let mut visible: Vec<Vec<u8>> = Vec::new();
    let mut cur = start;
    for _ in 0..256 {
        let x = cur?;
        let node = ast.decls.get(x);
        match node.kind() {
            DeclKind::TranslationUnit => {
                canonical.reverse();
                hidden.reverse();
                visible.reverse();
                return Some(Scope { canonical, hidden, visible });
            }
            DeclKind::LinkageSpec | DeclKind::Export => {}
            DeclKind::Namespace => {
                let data = ast.decls.namespace(x);
                let anonymous = data.is_some_and(|n| n.flags & NamespaceData::ANONYMOUS != 0)
                    || node.name().is_empty();
                let inline = data.is_some_and(NamespaceData::is_inline);
                if anonymous {
                    canonical.push(b"(anonymous)".to_vec());
                    hidden.push(true);
                } else {
                    let mut s = String::new();
                    ast.write_decl_name(x, false, &mut s);
                    let seg = s.into_bytes();
                    if !inline {
                        visible.push(seg.clone());
                    }
                    canonical.push(seg);
                    hidden.push(inline);
                }
            }
            _ => return None,
        }
        cur = node.ctx();
    }
    None
}

/// What a non-namespace declaration of kind `kind` is, for a person.
fn describe(kind: DeclKind) -> String {
    match kind {
        DeclKind::NamespaceAlias => "namespace alias".to_owned(),
        DeclKind::CXXRecord => "class".to_owned(),
        DeclKind::ClassTemplate => "class template".to_owned(),
        DeclKind::Typedef => "typedef".to_owned(),
        DeclKind::TypeAlias => "alias declaration".to_owned(),
        DeclKind::TypeAliasTemplate => "alias template".to_owned(),
        DeclKind::Enum => "enumeration".to_owned(),
        DeclKind::EnumConstant => "enumerator".to_owned(),
        DeclKind::Var => "variable".to_owned(),
        DeclKind::VarTemplate => "variable template".to_owned(),
        DeclKind::Function => "function".to_owned(),
        DeclKind::FunctionTemplate => "function template".to_owned(),
        DeclKind::Concept => "concept".to_owned(),
        DeclKind::Using | DeclKind::UsingShadow => "using-declaration".to_owned(),
        DeclKind::Binding => "structured binding".to_owned(),
        other => format!("{other:?}"),
    }
}

/// Whether a declaration of `kind` introduces a name into the scope it is a
/// member of (a specialisation, a member of a class, a parameter or a
/// directive does not).
fn declares_a_name(kind: DeclKind) -> bool {
    matches!(
        kind,
        DeclKind::Namespace
            | DeclKind::NamespaceAlias
            | DeclKind::CXXRecord
            | DeclKind::ClassTemplate
            | DeclKind::Typedef
            | DeclKind::TypeAlias
            | DeclKind::TypeAliasTemplate
            | DeclKind::Enum
            | DeclKind::EnumConstant
            | DeclKind::Var
            | DeclKind::VarTemplate
            | DeclKind::Function
            | DeclKind::FunctionTemplate
            | DeclKind::Concept
            | DeclKind::Using
            | DeclKind::UsingShadow
            | DeclKind::Binding
    )
}

/// A function, or a variable declared `extern`, declared at block scope: its
/// name enters the innermost enclosing namespace (`spec/edits.md` `name_taken`;
/// as `rename`'s `is_local_extern` and the digest's `Walk::is_local_extern` tell
/// one). A local class or an ordinary local variable is not one.
fn is_local_extern(ast: &Ast, d: DeclId) -> bool {
    let n = ast.decls.get(d);
    if n.misc().local_extern() {
        return true;
    }
    let candidate = n.kind() == DeclKind::Function
        || (n.kind() == DeclKind::Var
            && ast.decls.var(d).is_some_and(|v| v.spec.storage() == VarStorage::Extern));
    candidate
        && n.ctx().is_some_and(|c| {
            matches!(ast.decls.get(c).kind(), DeclKind::Function | DeclKind::CXXMethod)
                || ast.decls.function(c).is_some()
        })
}

/// The innermost namespace (or the translation unit) enclosing `d`.
fn innermost_namespace(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..256 {
        let x = cur?;
        if matches!(ast.decls.get(x).kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
            return Some(x);
        }
        cur = ast.decls.get(x).ctx();
    }
    None
}

/// Where a location lies in the translation unit's preprocessing order: the
/// chain of `#include` locations that entered it, outermost first (clang's
/// `isBeforeInTranslationUnit`). The class orders what has no file position
/// (`0`: the command line, predefines, restored definitions) before anything
/// entered from `<built-in>` (`1`: `-include`) before the main file (`2`).
type TuPos = (u8, Vec<Loc>);

fn tu_pos(sm: &SourceManager, main: FileId, loc: Loc) -> TuPos {
    let mut chain = Vec::new();
    let mut l = sm.expansion_loc(loc);
    for _ in 0..512 {
        if !l.is_valid() {
            break;
        }
        chain.push(l);
        l = sm.include_loc(l);
    }
    chain.reverse();
    let in_main = chain.first().and_then(|&l| sm.offset_of(l)).is_some_and(|(f, _)| f == main);
    (if in_main { 2 } else { 1 }, chain)
}

const NO_FILE_POS: TuPos = (0, Vec::new());

/// The least 1-based component of `--to` from `first_written` on (the
/// components the renamed opening spells; a shared parent prefix of a
/// multi-component `--from` is left as written) that an object-like macro
/// defined at `at` names (`0`: none): a `#define` or `-D` in effect there, not ended
/// before it by an `#undef`, `-U`, redefinition or `pop_macro`. A
/// function-like macro does not expand before `{` and is not one, nor is one
/// defined only after `at` (WP-193 fix round 3, WC1).
fn macro_component_at(
    pp: &PpRecord,
    sm: &SourceManager,
    main: FileId,
    syms: &[Option<Symbol>],
    first_written: usize,
    at: Loc,
) -> u64 {
    let here = tu_pos(sm, main, at);
    let undef_in_file: BTreeMap<Loc, bool> =
        pp.undefs().iter().map(|u| (u.hash, u.source == DefSource::File)).collect();
    let def_pos = |source: DefSource, hash: Loc| -> TuPos {
        if source == DefSource::File && hash.is_valid() {
            tu_pos(sm, main, hash)
        } else {
            NO_FILE_POS
        }
    };
    let mut best = 0u64;
    for def in pp.defs() {
        if def.def.is_function_like() || def.source == DefSource::Builtin {
            continue;
        }
        let name = def.def.name();
        let Some(k) = syms
            .iter()
            .enumerate()
            .skip(first_written)
            .find_map(|(k, s)| (*s == Some(name)).then_some(k))
        else {
            continue;
        };
        let start = def_pos(def.source, def.hash);
        if start >= here {
            continue;
        }
        let end = match def.ended {
            DefEnd::Live => None,
            DefEnd::Undef(l) => Some(if l.is_valid() && undef_in_file.get(&l) != Some(&false) {
                tu_pos(sm, main, l)
            } else {
                NO_FILE_POS
            }),
            DefEnd::Replaced(ix) => {
                let r = pp.def(ix);
                Some(def_pos(r.source, r.hash))
            }
            DefEnd::Popped(l) => Some(if l.is_valid() { tu_pos(sm, main, l) } else { NO_FILE_POS }),
        };
        if end.is_none_or(|e| e > here) {
            let depth = k as u64 + 1;
            if best == 0 || depth < best {
                best = depth;
            }
        }
    }
    best
}

/// Kind 32's openings by file path and open offset.
type Openings = BTreeMap<Vec<u8>, BTreeMap<u64, DestinationOpening>>;

/// The openings of `rule.from` in owned files that forbid a multi-component
/// tail or have a `--to` component as an object-like macro at their name token
/// (kind 32's `openings`; WP-193 fix round 3, WC1 and WC3), by file path and
/// open offset; and where the first owned opening of `rule.from` lies in the
/// translation unit's order (`None`: there is none, so nothing is renamed here).
fn collect_openings(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    syms: &[Option<Symbol>],
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<(Openings, Option<TuPos>), String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut openings: Openings = BTreeMap::new();
    let pp = unit.pp_record().ok_or(
        "extract_facts requires the preprocessing record (ParseOptions::pp_record): \
         `to_is_macro` reads the macros defined at each opening",
    )?;
    let main = unit.main_file().ok_or("unit has no main file")?;
    let tail_len = (rule.to.len() + 1).saturating_sub(rule.from.len());
    let mut first: Option<TuPos> = None;
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        if !ns_cache.under_from(ast, d) || ns_cache.path_with_anon(ast, d) != rule.from {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let Some((open_file, open_offset)) = opening_start(sm, ext.full) else { continue };
        if !file_cache.is_owned(open_file) {
            continue;
        }
        // FR5: the first place a rename of this TU declares a new prefix of `--to`.
        let at = if ext.full.lo.is_valid() { ext.full.lo } else { ast.decls.get(d).loc() };
        let pos = tu_pos(sm, main, at);
        if first.as_ref().is_none_or(|f| pos < *f) {
            first = Some(pos);
        }
        let Some(path) = file_cache.path(open_file).map(<[u8]>::to_vec) else { continue };
        // WD4 (FR4): the fold keys the opening by its close, which every reading of
        // the opening's text shares (`members`' block span).
        let Some((close_file, _, close)) = file_span_offsets(sm, ext.full) else { continue };
        if close_file != open_file || close <= open_offset {
            continue;
        }
        let forbids_tail = tail_len > 1
            && opening_forbids_multi_component_tail(ast, sm, d, ext, open_file, open_offset);
        let name_at = if ext.name.lo.is_valid() { ext.name.lo } else { ext.full.lo };
        let macro_depth = if syms.iter().any(Option::is_some) {
            macro_component_at(pp, sm, main, syms, rule.from.len() - 1, name_at)
        } else {
            0
        };
        if !forbids_tail && macro_depth == 0 {
            continue;
        }
        let e =
            openings.entry(path).or_default().entry(open_offset).or_insert(DestinationOpening {
                offset: open_offset,
                close,
                forbids_tail: false,
                macro_depth: 0,
            });
        e.forbids_tail |= forbids_tail;
        if macro_depth > 0 && (e.macro_depth == 0 || macro_depth < e.macro_depth) {
            e.macro_depth = macro_depth;
        }
    }
    Ok((openings, first))
}

/// A using-directive: the path of the namespace scope that holds it (`None` when
/// its context is not a namespace scope), and the path of the namespace it
/// nominates.
type Directive = (Option<Vec<Vec<u8>>>, Vec<Vec<u8>>);

/// What this translation unit knows of the prefixes of `--to` that decides
/// where else the last component of a prefix `to[..k]` would be found once the
/// rename declares it (WP-193 fix round 4, WD1, and fix round 5, WE1 and WE2,
/// `to_ambiguous`).
struct Exposure {
    /// `declared[j - 1]`: the TU declares the namespace `to[..j]` (an opening
    /// of it in its parent `to[..j-1]`) before the first owned opening of
    /// `rule.from` (fix round 5: one declared only after it leaves the uses in
    /// between to the new name), so the rename declares no new name there.
    declared: Vec<bool>,
    /// `inline[j - 1]`: some declaration of the namespace `to[..j]` is inline,
    /// so its members are found in its parent too.
    inline: Vec<bool>,
    /// `directive[k - 1]`: a using-directive nominates a namespace whose lookup
    /// finds the members of `to[..k-1]` (that namespace, one that holds it
    /// through inline namespaces only, or one that nominates such a namespace
    /// in turn): the new `to[..k]` is then found wherever the directive
    /// reaches.
    directive: Vec<bool>,
    /// Fix round 5 (WE1, WE2): the namespace every using-directive of the TU
    /// nominates, wherever it is written (file scope, a prefix scope of `--to`,
    /// an unrelated namespace, a block), as written paths. Every directive is a
    /// start, so the set is closed under "a namespace one of them nominates
    /// nominates another" (transitive reach) without a walk.
    nominated: BTreeSet<Vec<Vec<u8>>>,
}

impl Exposure {
    fn collect(
        unit: &Unit<'_>,
        rule: &MigrateRule,
        syms: &[Option<Symbol>],
        first_from: Option<&TuPos>,
    ) -> Exposure {
        let ast = unit.ast();
        let n = rule.to.len();
        let mut declared = vec![false; n];
        let mut inline = vec![false; n];
        if syms.iter().all(Option::is_none) {
            let directive = vec![false; n];
            return Exposure { declared, inline, directive, nominated: BTreeSet::new() };
        }
        let before_first_from = |d: DeclId| match (first_from, unit.main_file()) {
            (Some(first), Some(main)) => tu_pos(unit.sm(), main, ast.decls.get(d).loc()) < *first,
            _ => true,
        };
        let mut directives: Vec<Directive> = Vec::new();
        for d in ast.decls.ids() {
            let node = ast.decls.get(d);
            match node.kind() {
                DeclKind::Namespace => {
                    let Some(sym) = node.name().as_ident() else { continue };
                    for j in 1..=n {
                        if syms[j - 1] != Some(sym) {
                            continue;
                        }
                        if scope_of(ast, node.ctx())
                            .is_some_and(|s| s.canonical == rule.to[..j - 1])
                        {
                            declared[j - 1] |= before_first_from(d);
                            inline[j - 1] |=
                                ast.decls.namespace(d).is_some_and(NamespaceData::is_inline);
                        }
                    }
                }
                DeclKind::UsingDirective => {
                    let Some(t) = ast.using_target(d) else { continue };
                    let Some(nominated) = scope_of(ast, Some(ast.resolve_alias(t))) else {
                        continue;
                    };
                    let holder = scope_of(ast, node.ctx()).map(|s| s.canonical);
                    directives.push((holder, nominated.canonical));
                }
                _ => {}
            }
        }
        let mut directive = vec![false; n];
        for k in 2..=n {
            let parent = &rule.to[..k - 1];
            // Whether lookup in `ns` finds the members of `parent`.
            let finds = |ns: &[Vec<u8>]| {
                ns.len() <= parent.len()
                    && parent[..ns.len()] == *ns
                    && (ns.len()..parent.len()).all(|j| inline[j])
            };
            let mut reach: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
            let mut work: Vec<Vec<Vec<u8>>> = Vec::new();
            for (_, nominated) in &directives {
                if finds(nominated) && reach.insert(nominated.clone()) {
                    work.push(nominated.clone());
                }
            }
            // A namespace that nominates one found so is found so in turn.
            while let Some(ns) = work.pop() {
                for (holder, nominated) in &directives {
                    if let Some(h) = holder
                        && *nominated == ns
                        && reach.insert(h.clone())
                    {
                        work.push(h.clone());
                    }
                }
            }
            directive[k - 1] = !reach.is_empty();
        }
        let nominated = directives.into_iter().map(|(_, nominated)| nominated).collect();
        Exposure { declared, inline, directive, nominated }
    }

    /// Fix round 5 (WE1, WE2): whether some using-directive of the TU reaches
    /// the scope a declaration is a member of: it nominates that namespace, or
    /// one that holds it through inline and unnamed namespaces only. The
    /// conservative form: a name a directive brings anywhere may meet the new
    /// `to[..k]`, unqualified from a scope the directive applies to, or
    /// qualified where the directive is in `to[..m]` (`m < k`) or at global
    /// scope ([namespace.qual]); the exact rule depends on every use site.
    fn reached_by_directive(&self, scope: &Scope) -> bool {
        self.nominated.iter().any(|ns| scope.found_in(ns))
    }

    /// The path a qualified name sees `to[..m]` under: without its inline
    /// components.
    fn visible(&self, rule: &MigrateRule, m: usize) -> Vec<Vec<u8>> {
        (0..m).filter(|&j| !self.inline[j]).map(|j| rule.to[j].clone()).collect()
    }

    /// Whether a declaration named `to[k-1]` in a scope seen as `visible` would
    /// be found together with the new namespace `to[..k]`, or be hidden by it,
    /// after the rename declares it (`to_ambiguous`). Never when the TU already
    /// declares `to[..k]` before its first owned opening of `rule.from`: the
    /// rename then declares no new name (fix round 5: a declaration only after
    /// it leaves a use in between to find the new name). Otherwise:
    /// - in `to[..m]` for some `m < k`, through inline namespaces: an inline
    ///   parent exposes the new name there (lookup there finds both), and
    ///   lookup from inside `to[..k-1]` finds the new name first (it hides the
    ///   other);
    /// - anywhere, when a using-directive reaches the new name: unqualified
    ///   lookup then meets both in whatever scope the directive brings it to.
    fn ambiguous(&self, rule: &MigrateRule, k: usize, visible: &[Vec<u8>]) -> bool {
        if self.declared[k - 1] {
            return false;
        }
        self.directive[k - 1] || (0..k).any(|m| self.visible(rule, m) == visible)
    }
}

/// A name a declaration enters into a scope, as kind 32 judges it.
struct Named {
    sym: Symbol,
    /// The declaration's kind (for a `using enum` shadow, `EnumConstant`).
    kind: DeclKind,
    /// The declaration whose context is the scope the name enters (`scope_of`'s
    /// start).
    start: Option<DeclId>,
    /// Where the row points.
    loc: Loc,
    /// What the declaration is, for a person.
    what: String,
    /// The declaration (for a namespace, the one whose first declaration's
    /// inline-ness kind 32 records).
    decl: DeclId,
    /// A function or function template, which argument-dependent lookup may find
    /// wherever it is declared when its scope is a namespace: a friend's is its
    /// innermost enclosing namespace, a member function template's a class, which
    /// enters nothing (fix round 6, WF1).
    adl: bool,
}

/// The names declaration `d` enters into a namespace scope (or, for a function,
/// the names argument-dependent lookup may find), with the scope each enters:
/// - a declaration that `declares_a_name`, in its context; an unscoped enumerator
///   in its enumeration's context too ([dcl.enum]/11); a block-scope function or
///   `extern` variable in its innermost enclosing namespace (WC2);
/// - fix round 6 (WF2): each enumerator a `using enum` brings, in the scope of
///   the `using enum` ([enum.udecl]/2; Kiln's implicit `UsingShadow`s, listed by
///   `Ast::using_shadows`); each member of an anonymous union, in the scope the
///   union is declared in, at any depth of nested anonymous structs and unions
///   ([class.union.anon]/1; Kiln's implicit `IndirectField`s, one per member at
///   every level).
fn names_entered(ast: &Ast, d: DeclId) -> Vec<Named> {
    let node = ast.decls.get(d);
    let kind = node.kind();
    if node.has(DeclFlags::INVALID) {
        return Vec::new();
    }
    match kind {
        DeclKind::UsingEnum if !node.has(DeclFlags::IMPLICIT) => {
            return ast
                .using_shadows(d)
                .filter_map(|s| {
                    let sym = ast.decls.get(s).name().as_ident()?;
                    Some(Named {
                        sym,
                        kind: DeclKind::EnumConstant,
                        start: node.ctx(),
                        loc: node.loc(),
                        what: "enumerator a `using enum` brings".to_owned(),
                        decl: s,
                        adl: false,
                    })
                })
                .collect();
        }
        // Implicit by construction: the name is the anonymous union's member's.
        DeclKind::IndirectField => {
            let Some(sym) = node.name().as_ident() else { return Vec::new() };
            return vec![Named {
                sym,
                kind,
                start: node.ctx(),
                loc: node.loc(),
                what: "member of an anonymous union".to_owned(),
                decl: d,
                adl: false,
            }];
        }
        _ => {}
    }
    if !declares_a_name(kind) || is_synthetic_or_invalid(ast, d) {
        return Vec::new();
    }
    let Some(sym) = node.name().as_ident() else { return Vec::new() };
    // An unscoped enumerator is a member of the enumeration's scope's namespace
    // too ([dcl.enum]/11); a scoped one is not. A block-scope function or `extern`
    // variable enters its innermost enclosing namespace (WC2).
    let local_extern = is_local_extern(ast, d);
    let start = if local_extern {
        innermost_namespace(ast, d)
    } else if kind == DeclKind::EnumConstant {
        let Some(en) = node.ctx() else { return Vec::new() };
        if ast.decls.enumeration(en).is_none_or(EnumData::is_scoped) {
            return Vec::new();
        }
        ast.decls.get(en).ctx()
    } else {
        node.ctx()
    };
    let friend = node.misc().friend() != FriendKind::None;
    let mut what = describe(kind);
    if friend {
        what = format!("friend {what}");
    }
    if local_extern {
        what = format!("block-scope {what}");
    }
    vec![Named {
        sym,
        kind,
        start,
        loc: node.loc(),
        what,
        decl: d,
        adl: matches!(kind, DeclKind::Function | DeclKind::FunctionTemplate),
    }]
}

/// Kind 32's row for `named` at depth `k` of `--to`: its kind and what it is, or
/// `None` when the name cannot meet the new `to[..k]`.
fn classify(
    ast: &Ast,
    rule: &MigrateRule,
    exposure: &Exposure,
    named: &Named,
    scope: &Scope,
    k: usize,
) -> Option<(DestinationKind, String)> {
    let parent = &rule.to[..k - 1];
    if named.kind == DeclKind::Namespace && scope.canonical == parent {
        let first = ast.first(named.decl);
        let inline = ast.decls.namespace(first).is_some_and(NamespaceData::is_inline);
        let kind =
            if inline { DestinationKind::InlineNamespace } else { DestinationKind::Namespace };
        return Some((kind, "namespace".to_owned()));
    }
    if scope.visible == parent || scope.found_in(parent) {
        // A member of the parent as qualified lookup there sees it. For a
        // namespace, one reached through an inline or unnamed namespace:
        // `namespace acme {` in the parent would extend this namespace
        // ([namespace.def.general]/2 searches the inline namespace set).
        let what = if named.kind == DeclKind::Namespace {
            "namespace reached through an inline or unnamed namespace".to_owned()
        } else {
            named.what.clone()
        };
        return Some((DestinationKind::NotNamespace, what));
    }
    let at = if scope.canonical.is_empty() {
        "the global namespace".to_owned()
    } else {
        format!("`{}`", MigrateRule::format_path(&scope.canonical))
    };
    let what =
        if named.kind == DeclKind::Namespace { "namespace".to_owned() } else { named.what.clone() };
    // WD1 (FR4): found together with, or hidden by, the new `to[..k]`.
    // WE1 and WE2 (FR5): or brought by a using-directive, wherever it is.
    let how = if exposure.ambiguous(rule, k, &scope.visible) {
        ""
    } else if exposure.reached_by_directive(scope) {
        ", which a using-directive reaches"
    } else if named.adl {
        // WF1 (FR6): a function named `to[k-1]`, wherever it is declared, that
        // argument-dependent lookup may find from a call whose ordinary lookup
        // finds the new namespace instead, which turns argument-dependent lookup
        // off ([basic.lookup.argdep]/3). The conservative form: any such function.
        ", which argument-dependent lookup may find"
    } else {
        return None;
    };
    Some((DestinationKind::Ambiguous, format!("{what} in {at}{how}")))
}

/// The interned symbol of each component of `--to`; a component that no
/// identifier of the TU spells names nothing here.
fn to_symbols(unit: &Unit<'_>, rule: &MigrateRule) -> Vec<Option<Symbol>> {
    let ast = unit.ast();
    rule.to.iter().map(|c| std::str::from_utf8(c).ok().and_then(|s| ast.symbols().get(s))).collect()
}

#[allow(
    clippy::too_many_lines,
    reason = "one pass over the declarations: prefixes, exposures, block-scope names and openings"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<BTreeMap<Vec<u8>, DestinationFact>, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out: BTreeMap<Vec<u8>, BTreeSet<DestinationDecl>> = BTreeMap::new();

    let syms = to_symbols(unit, rule);

    // WC1 and WC3: the openings of `rule.from` in owned files.
    let (openings, first_from) = collect_openings(unit, rule, &syms, ns_cache, file_cache)?;
    // WD1, WE1 and WE2: where else a new prefix of `--to` would be found.
    let exposure = Exposure::collect(unit, rule, &syms, first_from.as_ref());

    for d in ast.decls.ids() {
        if syms.iter().all(Option::is_none) {
            break;
        }
        for named in names_entered(ast, d) {
            let depths: Vec<usize> =
                (1..=syms.len()).filter(|&k| syms[k - 1] == Some(named.sym)).collect();
            if depths.is_empty() {
                continue;
            }
            // A name whose scope is no namespace enters none: a member function
            // template, which argument-dependent lookup never finds, included. A friend
            // has its innermost enclosing namespace as its scope.
            let Some(scope) = scope_of(ast, named.start) else { continue };
            let loc = named.loc;
            if !loc.is_valid() {
                continue;
            }
            let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
            let Some((file, off)) = sm.offset_of(exp) else { continue };
            let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };
            for k in depths {
                let Some((kind, what)) = classify(ast, rule, &exposure, &named, &scope, k) else {
                    continue;
                };
                let entry = DestinationDecl { depth: k as u64, kind, offset: u64::from(off), what };
                out.entry(path.clone()).or_default().insert(entry);
            }
        }
    }

    let mut facts: BTreeMap<Vec<u8>, DestinationFact> = BTreeMap::new();
    for (file, decls) in out {
        facts
            .entry(file)
            .or_insert_with(|| DestinationFact { decls: Vec::new(), openings: Vec::new() })
            .decls = decls.into_iter().collect();
    }
    for (file, ops) in openings {
        facts
            .entry(file)
            .or_insert_with(|| DestinationFact { decls: Vec::new(), openings: Vec::new() })
            .openings = ops.into_values().collect();
    }
    Ok(facts)
}
