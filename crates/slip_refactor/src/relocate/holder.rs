//! Canonical holder resolution for written references and closure owners
//! (`spec/migrate.md` §10.6, WP-484).
//!
//! This module is the **single** place in `relocate` that reads a written
//! reference's raw holder (`WrittenRef::enclosing`, `WrittenRefs::holders`,
//! `TokenLessSelection::holder`) or a closure's raw owner (`Ast::closure_owner`)
//! and resolves it through Kiln's `WrittenRefs::text_owner` (`spec/ast.md`
//! §18.3.2) plus parameter projection (real function parameters -> their
//! function; template parameters -> their template).
//!
//! Every other module under `relocate/` obtains holders, closure owners, and
//! directive/using/alias identities exclusively through these accessors, so a
//! call site cannot bypass Kiln's link or forget parameter projection.

use std::collections::HashMap;

use slip_digest::query::Keys;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, DeclNode, FriendKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{
    REF_GROUP, RefRole, TokenLessSelection, WrittenRef, WrittenRefId, WrittenRefs,
};
use slip_kiln::kiln::source::Loc;
use slip_kiln::written::DetailedRef;

use super::{namespace_scope_unit, past_requires_body};

/// Lazy per-TU cache of template parameter -> owning template mappings used by
/// parameter projection.
#[derive(Debug, Default)]
pub(super) struct HolderCache {
    template_params: Option<HashMap<DeclId, DeclId>>,
}

impl HolderCache {
    /// Projects a canonical writer to its carrier declaration: a real function
    /// parameter to its function, a template parameter (including a template
    /// template parameter's own head parameter) to its template, and any other
    /// declaration to itself. Returns `None` for an unattached parameter (for
    /// example an explicit instantiation declarator's parameter).
    fn parameter_carrier(&mut self, ast: &Ast, owner: DeclId) -> Option<DeclId> {
        match ast.decls.get(owner).kind() {
            DeclKind::ParmVar => {
                ast.decls.get(owner).ctx().filter(|&f| ast.decls.function(f).is_some())
            }
            DeclKind::TemplateTypeParm
            | DeclKind::NonTypeTemplateParm
            | DeclKind::TemplateTemplateParm => {
                let map = self.template_params.get_or_insert_with(|| template_params(ast));
                let mut cur = owner;
                for _ in 0..64 {
                    let t = map.get(&cur).copied()?;
                    if ast.template_parm(t).is_none() {
                        return Some(t);
                    }
                    cur = t;
                }
                None
            }
            _ => Some(owner),
        }
    }
}

/// Template parameter -> the template (or partial specialisation) whose head
/// declares it.
fn template_params(ast: &Ast) -> HashMap<DeclId, DeclId> {
    let mut m = HashMap::new();
    for d in ast.decls.ids() {
        let list = ast
            .template_info(d)
            .map(|i| i.params)
            .or_else(|| ast.partial_spec_info(d).map(|(_, i)| i.params))
            .or_else(|| ast.template_parm(d).and_then(|p| p.params));
        if let Some(l) = list {
            for x in ast.lists.iter::<DeclId>(ast.templates.param_list(l).params) {
                m.entry(x).or_insert(d);
            }
        }
    }
    m
}

/// Internal result of the ONE holder-resolution step in `relocate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResolvedOwner {
    /// No holder was recorded.
    None,
    /// `text_owner` produced a real parameter with no owning function or
    /// template (such as an explicit instantiation declarator's parameter).
    Unattached(DeclId),
    /// Canonical writing declaration (function, template, class, namespace,
    /// translation unit, etc.).
    Decl(DeclId),
}

/// The **sole** place in `relocate` that calls `WrittenRefs::text_owner`
/// (Kiln `spec/ast.md` §18.3.2) and projects real parameters to their owning
/// function or template.
fn resolve(
    ast: &Ast,
    refs: &WrittenRefs,
    cache: &mut HolderCache,
    raw: Option<DeclId>,
) -> ResolvedOwner {
    let Some(raw) = raw else { return ResolvedOwner::None };
    let owner = refs.text_owner(raw);
    match cache.parameter_carrier(ast, owner) {
        Some(carrier) => ResolvedOwner::Decl(carrier),
        None => ResolvedOwner::Unattached(owner),
    }
}

/// Where a reference's text lives for keyless ties and lookup holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Holder {
    /// A namespace-scope unit (moved or stayed by its own key).
    Unit(DeclId),
    /// Text no declaration holds (a namespace's or linkage block's own, an
    /// explicit instantiation of a function, a lambda owned by no declaration):
    /// attributed by position to the member span holding it.
    Text,
    /// Text outside every namespace (the translation unit's): it never moves.
    Outside,
}

/// One step of walking a closure's owning declaration (`Ast::closure_owner`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClosureStep {
    /// `w` is not a closure with an owner.
    None,
    /// The closure is owned by the translation unit.
    Outside,
    /// The closure is owned by a namespace, linkage block, or `export` block.
    NamespaceOrBlock,
    /// The closure is owned by an unattached parameter.
    UnattachedParam,
    /// The closure is owned by this canonical writing declaration.
    Decl(DeclId),
}

/// Opaque handle to a `holds.rs` row's holders; raw `DeclId`s are resolved
/// exclusively inside this module.
#[derive(Clone, Copy, Debug)]
pub(super) enum RowHolders {
    Entry(WrittenRefId),
    TokenLess(Option<DeclId>),
}

impl RowHolders {
    pub(super) fn for_entry(id: WrittenRefId) -> Self {
        Self::Entry(id)
    }

    pub(super) fn for_token_less(tl: &TokenLessSelection) -> Self {
        Self::TokenLess(tl.holder)
    }

    /// Resolves every holder of the row through [`resolve`] and maps each to a
    /// [`Holder`]. Returns `None` only for a token-less selection whose
    /// `holder` Kiln did not record (`holds.rs` Rule 5).
    pub(super) fn resolve_holders(
        self,
        ast: &Ast,
        refs: &WrittenRefs,
        keys: &Keys<'_>,
        cache: &mut HolderCache,
    ) -> Option<Vec<Holder>> {
        match self {
            Self::Entry(id) => {
                let row = refs.get(id);
                let raw = if row.flags & REF_GROUP != 0 {
                    refs.holders(id)
                } else {
                    row.enclosing.as_slice()
                };
                Some(if raw.is_empty() {
                    vec![Holder::Text]
                } else {
                    raw.iter().map(|&h| of_raw(ast, refs, keys, cache, Some(h))).collect()
                })
            }
            Self::TokenLess(raw) => raw.map(|h| vec![of_raw(ast, refs, keys, cache, Some(h))]),
        }
    }
}

/// Canonical writing declaration of written reference `id`, after Kiln's
/// `text_owner` and parameter projection (`None` when absent or unattached).
pub(super) fn writer_of(ast: &Ast, id: WrittenRefId, cache: &mut HolderCache) -> Option<DeclId> {
    match resolve(ast, &ast.written_refs, cache, ast.written_refs.get(id).enclosing) {
        ResolvedOwner::Decl(d) => Some(d),
        ResolvedOwner::Unattached(_) | ResolvedOwner::None => None,
    }
}

/// Canonical writing declaration of written reference `id`, falling back to
/// the unattached parameter declaration itself when a caller needs its lexical
/// context (such as `Start::Holder` side lookup or namespace-scope unit
/// projection for an explicit instantiation declarator).
pub(super) fn lexical_writer_of(
    ast: &Ast,
    id: WrittenRefId,
    cache: &mut HolderCache,
) -> Option<DeclId> {
    match resolve(ast, &ast.written_refs, cache, ast.written_refs.get(id).enclosing) {
        ResolvedOwner::Decl(d) | ResolvedOwner::Unattached(d) => Some(d),
        ResolvedOwner::None => None,
    }
}

/// The unit whose text writes reference `id` ([`text_unit`] of its canonical
/// writer).
pub(super) fn writer_unit_of(
    ast: &Ast,
    keys: &Keys<'_>,
    id: WrittenRefId,
    cache: &mut HolderCache,
) -> Option<DeclId> {
    lexical_writer_of(ast, id, cache).and_then(|h| text_unit(ast, keys, cache, h))
}

/// The unit whose text holds declaration `d`, or `None` when Slip knows no unit
/// that holds the text ([`unit_holding`]; WP-569): none does, or Kiln's
/// `closure_owner` names the namespace for a lambda that one holds. The requalifier's pins and bringer holders name
/// units through this: a closure type can have a key, but no members fact
/// records it (`spec/migrate.md` §2.2, kind 3).
pub(super) fn text_unit(
    ast: &Ast,
    keys: &Keys<'_>,
    cache: &mut HolderCache,
    d: DeclId,
) -> Option<DeclId> {
    match unit_holding(ast, keys, cache, d) {
        Holder::Unit(u) => Some(u),
        Holder::Text | Holder::Outside => None,
    }
}

/// The unit a tie or an ownership entry names for declaration `d` (WP-569): the one
/// whose text holds it ([`text_unit`]). When Slip knows no unit that holds the text (a
/// lambda in a `static_assert`, or one Kiln gives to the namespace), the closure itself:
/// it has no key, so a tie to it keeps the other end where it is
/// (`FriendTies::by_keyless_unit`) and an ownership entry names no unit.
pub(super) fn unit_or_closure(
    ast: &Ast,
    keys: &Keys<'_>,
    cache: &mut HolderCache,
    d: DeclId,
) -> DeclId {
    text_unit(ast, keys, cache, d).unwrap_or_else(|| namespace_scope_unit(ast, keys, d))
}

/// Maps a single raw holder (from `enclosing`, `holders`, or `TokenLess`) to a
/// [`Holder`] via [`resolve`] and [`unit_holding`].
fn of_raw(
    ast: &Ast,
    refs: &WrittenRefs,
    keys: &Keys<'_>,
    cache: &mut HolderCache,
    raw: Option<DeclId>,
) -> Holder {
    let decl = match resolve(ast, refs, cache, raw) {
        ResolvedOwner::Decl(d) => d,
        ResolvedOwner::None | ResolvedOwner::Unattached(_) => return Holder::Text,
    };
    match ast.decls.get(decl).kind() {
        DeclKind::TranslationUnit => Holder::Outside,
        DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => Holder::Text,
        _ => unit_holding(ast, keys, cache, decl),
    }
}

/// Resolves the [`Holder`] of written reference `id` against `refs`.
pub(super) fn of_ref(
    ast: &Ast,
    refs: &WrittenRefs,
    keys: &Keys<'_>,
    cache: &mut HolderCache,
    id: WrittenRefId,
) -> Holder {
    of_raw(ast, refs, keys, cache, refs.get(id).enclosing)
}

/// Resolves the [`Holder`] of a [`DetailedRef`] through [`resolve`].
pub(super) fn of_detailed_ref(
    ast: &Ast,
    keys: &Keys<'_>,
    cache: &mut HolderCache,
    name: &DetailedRef,
) -> Holder {
    of_raw(ast, &ast.written_refs, keys, cache, name.enclosing)
}

/// Canonical writing declaration of a [`DetailedRef`], falling back to an
/// unattached parameter declaration when a caller needs its lexical scope.
pub(super) fn lexical_writer_of_detailed(
    ast: &Ast,
    cache: &mut HolderCache,
    name: &DetailedRef,
) -> Option<DeclId> {
    match resolve(ast, &ast.written_refs, cache, name.enclosing) {
        ResolvedOwner::Decl(d) | ResolvedOwner::Unattached(d) => Some(d),
        ResolvedOwner::None => None,
    }
}

/// Resolves every holder recorded on a definition-time lookup row (`holds.rs`).
/// Returns an empty vector iff Kiln recorded neither a holder group nor an
/// `enclosing` declaration.
pub(super) fn definition_holders(
    ast: &Ast,
    refs: &WrittenRefs,
    keys: &Keys<'_>,
    cache: &mut HolderCache,
    id: WrittenRefId,
) -> Vec<Holder> {
    let row = refs.get(id);
    let raw = if row.flags & REF_GROUP != 0 { refs.holders(id) } else { row.enclosing.as_slice() };
    raw.iter().map(|&h| of_raw(ast, refs, keys, cache, Some(h))).collect()
}

/// Resolves one closure-owner hop (`Ast::closure_owner`) through [`resolve`].
pub(super) fn closure_owner(ast: &Ast, cache: &mut HolderCache, w: DeclId) -> ClosureStep {
    let Some(raw) = ast.closure_owner(w) else { return ClosureStep::None };
    match resolve(ast, &ast.written_refs, cache, Some(raw)) {
        ResolvedOwner::None => ClosureStep::None,
        ResolvedOwner::Unattached(_) => ClosureStep::UnattachedParam,
        ResolvedOwner::Decl(owner) => match ast.decls.get(owner).kind() {
            DeclKind::TranslationUnit => ClosureStep::Outside,
            DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                ClosureStep::NamespaceOrBlock
            }
            _ => ClosureStep::Decl(owner),
        },
    }
}

/// The next declaration up `World::opening_of`'s chain from `x`: for a closure
/// type whose lambda-expression Kiln records in the text of a declaration other
/// than its default context, that owner resolved through [`resolve`]; otherwise
/// Kiln's lexical context.
pub(super) fn closure_text_ctx(ast: &Ast, cache: &mut HolderCache, x: DeclId) -> Option<DeclId> {
    match ast.closure_owner(x) {
        Some(o) if o != ast.closure_owner_default(ast.first(x)) => {
            match resolve(ast, &ast.written_refs, cache, Some(o)) {
                ResolvedOwner::Decl(d) | ResolvedOwner::Unattached(d) => Some(d),
                ResolvedOwner::None => None,
            }
        }
        _ => ast.decls.lexical_ctx(x),
    }
}

/// WK1 (FR12): the unit whose text holds declaration `d`: its namespace-scope
/// unit, and, while that is a closure type, the unit of the declaration owning
/// the lambda ([`closure_owner`]).
pub(super) fn unit_holding(
    ast: &Ast,
    keys: &Keys<'_>,
    cache: &mut HolderCache,
    d: DeclId,
) -> Holder {
    let mut w = past_requires_body(ast, keys, d, namespace_scope_unit(ast, keys, d));
    for _ in 0..64 {
        match closure_owner(ast, cache, w) {
            ClosureStep::None => return Holder::Unit(w),
            ClosureStep::Outside => return Holder::Outside,
            ClosureStep::NamespaceOrBlock | ClosureStep::UnattachedParam => return Holder::Text,
            ClosureStep::Decl(t) => {
                w = past_requires_body(ast, keys, t, namespace_scope_unit(ast, keys, t));
            }
        }
    }
    Holder::Text
}

/// Specialisation holders recorded on a `SpecTarget` written reference
/// (`ownership.rs`): returns empty for any other role.
pub(super) fn spec_target_holders(refs: &WrittenRefs, id: WrittenRefId) -> &[DeclId] {
    if refs.get(id).role == RefRole::SpecTarget { refs.holders(id) } else { &[] }
}

/// The `UsingDirective` declaration owning a `RefRole::UsingDirective` row in
/// `refs` (directive identity, never a prototype parameter).
pub(super) fn using_directive_in(
    ast: &Ast,
    refs: &WrittenRefs,
    id: WrittenRefId,
) -> Option<DeclId> {
    let row = refs.get(id);
    if row.role != RefRole::UsingDirective {
        return None;
    }
    row.enclosing.filter(|&d| ast.decls.get(d).kind() == DeclKind::UsingDirective)
}

/// The `UsingDirective` declaration owning a `RefRole::UsingDirective` row
/// (directive identity, never a prototype parameter).
pub(super) fn using_directive_of(ast: &Ast, id: WrittenRefId) -> Option<DeclId> {
    using_directive_in(ast, &ast.written_refs, id)
}

/// The `Using` or `UsingEnum` declaration owning a `RefRole::UsingDecl` row
/// ([`using_decl_of_row`]).
pub(super) fn using_decl_of(ast: &Ast, id: WrittenRefId) -> Option<DeclId> {
    using_decl_of_row(ast, ast.written_refs.get(id))
}

/// The declaration owning `row` when `row.role == RefRole::UsingDecl`: the
/// `Using` of a using-declarator or the `UsingEnum` of `using enum E;`, the one
/// Kiln's `Ast::shadow_using` gives for each shadow it introduced (WP-580). The
/// row names what the declaration names: a using-declarator's target set, or the
/// enumeration, never its enumerators.
pub(super) fn using_decl_of_row(ast: &Ast, row: &WrittenRef) -> Option<DeclId> {
    if row.role != RefRole::UsingDecl {
        return None;
    }
    row.enclosing
        .filter(|&d| matches!(ast.decls.get(d).kind(), DeclKind::Using | DeclKind::UsingEnum))
}

/// The `NamespaceAlias` declaration owning a `RefRole::NamespaceAlias` row.
pub(super) fn namespace_alias_of(ast: &Ast, id: WrittenRefId) -> Option<DeclId> {
    let row = ast.written_refs.get(id);
    if row.role != RefRole::NamespaceAlias {
        return None;
    }
    row.enclosing.filter(|&d| ast.decls.get(d).kind() == DeclKind::NamespaceAlias)
}

/// True iff written reference `r` is a friend tag declarator (`friend class X;`
/// held by the granting class or a `Friend` / `FriendTemplate` declaration).
pub(super) fn is_friend_declarator(ast: &Ast, r: &WrittenRef) -> bool {
    r.enclosing.is_some_and(|h| {
        let n = ast.decls.get(h);
        let held_by_class = matches!(
            n.kind(),
            DeclKind::CXXRecord
                | DeclKind::ClassTemplateSpecialization
                | DeclKind::ClassTemplatePartialSpecialization
        ) && r.entity.is_none_or(|e| ast.entity_key(e) != ast.entity_key(h));
        held_by_class
            || matches!(n.kind(), DeclKind::Friend | DeclKind::FriendTemplate)
            || n.misc().friend() != FriendKind::None
    })
}

/// The location of the friend declaration whose text holds declaration `d`, `d`
/// itself included. The friend and the function it declares have the same one.
pub(super) fn friend_around(ast: &Ast, cache: &mut HolderCache, d: DeclId) -> Option<Loc> {
    std::iter::successors(Some(d), |&x| closure_text_ctx(ast, cache, x))
        .take(64)
        .filter(|&x| ast.closure_owner(x).is_none())
        .map(|x| ast.decls.get(x))
        .take_while(|n| {
            !matches!(
                n.kind(),
                DeclKind::CXXRecord
                    | DeclKind::ClassTemplateSpecialization
                    | DeclKind::ClassTemplatePartialSpecialization
                    | DeclKind::Namespace
                    | DeclKind::TranslationUnit
            )
        })
        .find(|n| {
            matches!(n.kind(), DeclKind::Friend | DeclKind::FriendTemplate)
                || n.misc().friend() != FriendKind::None
        })
        .map(DeclNode::loc)
}

#[cfg(test)]
mod tests {
    use super::super::{FileCache, unit_key};
    use super::*;
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

    /// Structural guard (WP-484 F1, F3): outside `holder.rs`, no production
    /// code under `crates/slip_refactor/src/relocate/` may read a written
    /// reference's raw `enclosing` field, `TokenLessSelection::holder`,
    /// `WrittenRefs::holders`, `WrittenRefs::text_owner`,
    /// `WrittenRefs::prototype_param_owner`, or `Ast::closure_owner` — whether
    /// by field/method access or struct destructuring — including production
    /// items that follow a mid-file `#[cfg(test)]` item.
    #[test]
    fn wp484_no_raw_written_holder_reads_outside_holder_module() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/relocate");
        let mut files = Vec::new();
        collect_rs(&root, &mut files);
        files.sort();
        let mut violations = Vec::new();
        for path in files {
            if path.file_name().is_some_and(|n| n == "holder.rs") {
                continue;
            }
            let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            let text = std::fs::read_to_string(&path).unwrap();
            violations.extend(scan_production_source(&rel, &text));
        }
        assert!(
            violations.is_empty(),
            "raw written-reference holder reads outside holder.rs:\n{}",
            violations.join("\n")
        );
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Tok {
        Ident(String),
        Punct(char),
        ColonColon,
        Other,
    }

    #[allow(clippy::too_many_lines, reason = "Rust token scanner for structural guard")]
    fn lex_rust(text: &str) -> Vec<(usize, Tok)> {
        let b = text.as_bytes();
        let n = b.len();
        let mut i = 0;
        let mut line = 1usize;
        let mut out = Vec::new();
        while i < n {
            match b[i] {
                b'\n' => {
                    line += 1;
                    i += 1;
                }
                b' ' | b'\t' | b'\r' => i += 1,
                b'/' if i + 1 < n && b[i + 1] == b'/' => {
                    i += 2;
                    while i < n && b[i] != b'\n' {
                        i += 1;
                    }
                }
                b'/' if i + 1 < n && b[i + 1] == b'*' => {
                    i += 2;
                    let mut depth = 1usize;
                    while i < n && depth > 0 {
                        if b[i] == b'\n' {
                            line += 1;
                            i += 1;
                        } else if i + 1 < n && b[i] == b'/' && b[i + 1] == b'*' {
                            depth += 1;
                            i += 2;
                        } else if i + 1 < n && b[i] == b'*' && b[i + 1] == b'/' {
                            depth -= 1;
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                }
                b'"' => {
                    i += 1;
                    while i < n {
                        if b[i] == b'\\' {
                            if i + 1 < n && b[i + 1] == b'\n' {
                                line += 1;
                            }
                            i = (i + 2).min(n);
                        } else if b[i] == b'"' {
                            i += 1;
                            break;
                        } else {
                            if b[i] == b'\n' {
                                line += 1;
                            }
                            i += 1;
                        }
                    }
                    out.push((line, Tok::Other));
                }
                b'b' if i + 1 < n && b[i + 1] == b'"' => {
                    i += 1; // let '"' arm handle the string
                }
                b'r' | b'b'
                    if (b[i] == b'r' || (i + 1 < n && b[i + 1] == b'r'))
                        && is_raw_string_start(b, if b[i] == b'r' { i } else { i + 1 }) =>
                {
                    let r_pos = if b[i] == b'r' { i } else { i + 1 };
                    let mut hashes = 0usize;
                    let mut j = r_pos + 1;
                    while j < n && b[j] == b'#' {
                        hashes += 1;
                        j += 1;
                    }
                    // b[j] == b'"'
                    j += 1;
                    while j < n {
                        if b[j] == b'\n' {
                            line += 1;
                            j += 1;
                        } else if b[j] == b'"'
                            && j + 1 + hashes <= n
                            && b[j + 1..j + 1 + hashes].iter().all(|&c| c == b'#')
                        {
                            j += 1 + hashes;
                            break;
                        } else {
                            j += 1;
                        }
                    }
                    i = j;
                    out.push((line, Tok::Other));
                }
                b'\'' => {
                    // Distinguish char literal ('x', '\n', '\x7f', '\u{...}') from lifetime ('a).
                    if let Some(end) = char_literal_end(b, i) {
                        i = end;
                        out.push((line, Tok::Other));
                    } else {
                        i += 1;
                        out.push((line, Tok::Other));
                    }
                }
                b'b' if i + 1 < n && b[i + 1] == b'\'' => {
                    if let Some(end) = char_literal_end(b, i + 1) {
                        i = end;
                        out.push((line, Tok::Other));
                    } else {
                        i += 1;
                        out.push((line, Tok::Ident("b".to_owned())));
                    }
                }
                c if c.is_ascii_alphabetic() || c == b'_' => {
                    let start = i;
                    while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                        i += 1;
                    }
                    out.push((line, Tok::Ident(text[start..i].to_owned())));
                }
                b':' if i + 1 < n && b[i + 1] == b':' => {
                    out.push((line, Tok::ColonColon));
                    i += 2;
                }
                c @ (b'#' | b'[' | b']' | b'{' | b'}' | b'(' | b')' | b'.' | b':' | b',' | b';'
                | b'=') => {
                    out.push((line, Tok::Punct(c as char)));
                    i += 1;
                }
                _ => {
                    out.push((line, Tok::Other));
                    i += 1;
                }
            }
        }
        out
    }

    fn is_raw_string_start(b: &[u8], r_pos: usize) -> bool {
        let mut j = r_pos + 1;
        while j < b.len() && b[j] == b'#' {
            j += 1;
        }
        j < b.len() && b[j] == b'"'
    }

    fn char_literal_end(b: &[u8], quote: usize) -> Option<usize> {
        let n = b.len();
        if quote + 2 >= n {
            return None;
        }
        if b[quote + 1] == b'\\' {
            let mut j = quote + 2;
            while j < n && b[j] != b'\n' {
                if b[j] == b'\'' {
                    return Some(j + 1);
                }
                j += 1;
            }
            None
        } else if b[quote + 1] != b'\n' && b[quote + 2] == b'\'' {
            Some(quote + 3)
        } else {
            None
        }
    }

    /// Returns true if `tokens[i..]` starts with `#[cfg(test)]`, and returns
    /// the index just past the closing `]`.
    fn match_cfg_test_attr(tokens: &[(usize, Tok)], i: usize) -> Option<usize> {
        let is_p = |idx: usize, c: char| tokens.get(idx).is_some_and(|(_, t)| *t == Tok::Punct(c));
        let is_id = |idx: usize, s: &str| {
            tokens.get(idx).is_some_and(|(_, t)| matches!(t, Tok::Ident(id) if id == s))
        };
        if is_p(i, '#')
            && is_p(i + 1, '[')
            && is_id(i + 2, "cfg")
            && is_p(i + 3, '(')
            && is_id(i + 4, "test")
            && is_p(i + 5, ')')
            && is_p(i + 6, ']')
        {
            Some(i + 7)
        } else {
            None
        }
    }

    /// Skips any stacked attributes `#[...]` and the attributed item (either
    /// ending at `;` at brace depth 0, or ending at the matching `}` of its
    /// first `{ ... }` block).
    fn skip_attributed_item(tokens: &[(usize, Tok)], mut i: usize) -> usize {
        let n = tokens.len();
        // Skip any following outer attributes `#[...]` on the same item.
        while i + 1 < n && tokens[i].1 == Tok::Punct('#') && tokens[i + 1].1 == Tok::Punct('[') {
            i += 2;
            let mut bracket = 1usize;
            while i < n && bracket > 0 {
                match tokens[i].1 {
                    Tok::Punct('[') => bracket += 1,
                    Tok::Punct(']') => bracket -= 1,
                    _ => {}
                }
                i += 1;
            }
        }
        // Scan the item header until `;` or `{ ... }`.
        let mut brace = 0usize;
        let mut saw_brace = false;
        while i < n {
            match tokens[i].1 {
                Tok::Punct('{') => {
                    brace += 1;
                    saw_brace = true;
                }
                Tok::Punct('}') => {
                    if brace > 0 {
                        brace -= 1;
                        if saw_brace && brace == 0 {
                            return i + 1;
                        }
                    } else {
                        return i;
                    }
                }
                Tok::Punct(';') if !saw_brace && brace == 0 => {
                    return i + 1;
                }
                _ => {}
            }
            i += 1;
        }
        i
    }

    /// Scans all production (non-`#[cfg(test)]`) items of `text` for forbidden
    /// raw written-reference holder reads: method calls, `.enclosing`/`.holder`
    /// field accesses, and `enclosing:`/`holder:` (or shorthand) struct field
    /// patterns.
    fn scan_production_source(rel: &str, text: &str) -> Vec<String> {
        let tokens = lex_rust(text);
        let mut prod = Vec::with_capacity(tokens.len());
        let mut i = 0;
        while i < tokens.len() {
            if let Some(after_attr) = match_cfg_test_attr(&tokens, i) {
                i = skip_attributed_item(&tokens, after_attr);
            } else {
                prod.push(tokens[i].clone());
                i += 1;
            }
        }

        let mut violations = Vec::new();
        let mut brace_stack: Vec<(Option<String>, usize)> = Vec::new();
        let mut paren_depth = 0usize;
        for idx in 0..prod.len() {
            let (line_no, ref tok) = prod[idx];
            match tok {
                Tok::Punct('(') => paren_depth += 1,
                Tok::Punct(')') => paren_depth = paren_depth.saturating_sub(1),
                Tok::Punct('{') => {
                    let prev_ident = idx.checked_sub(1).and_then(|p| match &prod[p].1 {
                        Tok::Ident(name) => Some(name.clone()),
                        _ => None,
                    });
                    brace_stack.push((prev_ident, paren_depth));
                }
                Tok::Punct('}') => {
                    brace_stack.pop();
                }
                Tok::Punct('.') => {
                    if let Some((_, Tok::Ident(name))) = prod.get(idx + 1) {
                        let is_call = prod.get(idx + 2).is_some_and(|(_, t)| *t == Tok::Punct('('));
                        if is_call
                            && matches!(
                                name.as_str(),
                                "text_owner"
                                    | "prototype_param_owner"
                                    | "holders"
                                    | "closure_owner"
                            )
                        {
                            violations.push(format!("{rel}:{line_no}: forbidden `.{name}(`"));
                        } else if matches!(name.as_str(), "enclosing" | "holder") && !is_call {
                            violations.push(format!("{rel}:{line_no}: raw `.{name}` read"));
                        }
                    }
                }
                Tok::ColonColon => {
                    let is_holder_mod = matches!(idx.checked_sub(1).map(|p| &prod[p].1), Some(Tok::Ident(p)) if p == "holder");
                    if !is_holder_mod
                        && let Some((_, Tok::Ident(name))) = prod.get(idx + 1)
                        && prod.get(idx + 2).is_some_and(|(_, t)| *t == Tok::Punct('('))
                        && matches!(
                            name.as_str(),
                            "text_owner" | "prototype_param_owner" | "holders" | "closure_owner"
                        )
                    {
                        violations.push(format!("{rel}:{line_no}: forbidden `::{name}(`"));
                    }
                }
                Tok::Ident(name) if matches!(name.as_str(), "enclosing" | "holder") => {
                    let Some((struct_name, brace_paren)) = brace_stack.last() else {
                        continue;
                    };
                    if paren_depth != *brace_paren {
                        continue;
                    }
                    // `HoldRow { ..., holder: ... }` constructs Slip's own resolved HoldRow.
                    if name == "holder" && struct_name.as_deref() == Some("HoldRow") {
                        continue;
                    }
                    let mut before = idx;
                    while before > 0
                        && matches!(&prod[before - 1].1, Tok::Ident(kw) if kw == "ref" || kw == "mut")
                    {
                        before -= 1;
                    }
                    let prev = before.checked_sub(1).map(|p| &prod[p].1);
                    let next = prod.get(idx + 1).map(|(_, t)| t);
                    let is_named_field = before == idx
                        && matches!(next, Some(Tok::Punct(':')))
                        && matches!(prev, Some(Tok::Punct('{' | ',')));
                    let is_shorthand_field = matches!(prev, Some(Tok::Punct('{' | ',')))
                        && matches!(next, Some(Tok::Punct(',' | '}')));
                    if is_named_field || is_shorthand_field {
                        violations
                            .push(format!("{rel}:{line_no}: raw `{name}` field pattern / literal"));
                    }
                }
                _ => {}
            }
        }
        violations
    }

    fn collect_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                collect_rs(&p, out);
            } else if p.extension().is_some_and(|e| e == "rs") {
                out.push(p);
            }
        }
    }

    /// Guard self-test (WP-484 F3, F5): verifies that a mid-file `#[cfg(test)] fn`
    /// is skipped without blinding the guard to production code after it
    /// (MG1), that destructuring reads (`enclosing:` / `holder:`, plain and
    /// `ref`/`mut`/`ref mut` shorthand forms, MG2/MG3/MG4) and fully-qualified
    /// path calls (`::text_owner(`, `::holders(`, `::prototype_param_owner(`,
    /// `::closure_owner(`, MG5) are caught while legitimate `HoldRow { holder: }`
    /// literals and `holder: Holder` parameters are allowed.
    #[test]
    fn wp484_holder_guard_catches_mid_file_cfg_test_and_destructuring() {
        let fixture = "\
#[cfg(test)]
pub(super) fn test_only_helper(r: &WrittenRef) -> Option<DeclId> {
    let WrittenRef { enclosing: ok_in_test, .. } = *r;
    ok_in_test.or(r.enclosing)
}

fn production_after_cfg_test(r: &WrittenRef, tl: &TokenLessSelection, holder: Holder) {
    let _ok_hold = HoldRow { holder: Some(holder) };
    let _ok_wrap = holder::closure_owner(ast, &mut holders, writer);
    let _mg1 = r.enclosing;
    let &WrittenRef { enclosing: _mg2, .. } = r;
    let WrittenRef { enclosing, .. } = *r;
    let TokenLessSelection { holder: _mg3, .. } = *tl;
    let WrittenRef { ref enclosing, .. } = *r;
    let WrittenRef { mut enclosing, .. } = *r;
    let TokenLessSelection { ref mut holder, .. } = *tl;
    let _ = WrittenRefs::text_owner(&ast.written_refs, e);
    let _ = WrittenRefs::holders(&ast.written_refs, e);
    let _ = WrittenRefs::prototype_param_owner(&ast.written_refs, e);
    let _ = Ast::closure_owner(ast, e);
    let _ = (enclosing, _mg1, _mg2, _mg3, _ok_hold, _ok_wrap, holder);
}

#[cfg(test)]
mod tests {
    fn in_test_mod(r: &WrittenRef) {
        let _ = r.enclosing;
    }
}
";
        let hits = scan_production_source("fixture.rs", fixture);
        assert_eq!(
            hits,
            vec![
                "fixture.rs:10: raw `.enclosing` read".to_owned(),
                "fixture.rs:11: raw `enclosing` field pattern / literal".to_owned(),
                "fixture.rs:12: raw `enclosing` field pattern / literal".to_owned(),
                "fixture.rs:13: raw `holder` field pattern / literal".to_owned(),
                "fixture.rs:14: raw `enclosing` field pattern / literal".to_owned(),
                "fixture.rs:15: raw `enclosing` field pattern / literal".to_owned(),
                "fixture.rs:16: raw `holder` field pattern / literal".to_owned(),
                "fixture.rs:17: forbidden `::text_owner(`".to_owned(),
                "fixture.rs:18: forbidden `::holders(`".to_owned(),
                "fixture.rs:19: forbidden `::prototype_param_owner(`".to_owned(),
                "fixture.rs:20: forbidden `::closure_owner(`".to_owned(),
            ],
            "unexpected guard hits: {hits:#?}"
        );
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct TagRow {
        line: usize,
        writer: Option<String>,
        lexical: Option<String>,
        unit: Option<String>,
        holder: Option<String>,
    }

    fn collect_tag_rows(ast: &Ast, sm: &slip_kiln::kiln::source::SourceManager) -> Vec<TagRow> {
        let refs = &ast.written_refs;
        let path = b"/src/m.cpp";
        let subject_path = |_| path.to_vec();
        let input = slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
        let keys = Keys::new(&input);
        let mut cache = HolderCache::default();
        let mut out = Vec::new();
        for (id, row) in refs.iter() {
            if row.role != RefRole::Type
                || row.entity.is_none_or(|e| slip_digest::display_name(ast, e) != "legacy::Tag")
            {
                continue;
            }
            let line = sm.line_col(row.range.lo).unwrap().line as usize;
            let holder = of_ref(ast, refs, &keys, &mut cache, id);
            assert_eq!(
                RowHolders::for_entry(id).resolve_holders(ast, refs, &keys, &mut cache).unwrap(),
                vec![holder]
            );
            assert_eq!(definition_holders(ast, refs, &keys, &mut cache, id), vec![holder]);
            let fmt = |d| slip_digest::display_name(ast, d);
            out.push(TagRow {
                line,
                writer: writer_of(ast, id, &mut cache).map(fmt),
                lexical: lexical_writer_of(ast, id, &mut cache).map(fmt),
                unit: writer_unit_of(ast, &keys, id, &mut cache).map(fmt),
                holder: Some(match holder {
                    Holder::Unit(u) => fmt(u),
                    Holder::Text => "<text>".to_owned(),
                    Holder::Outside => "<outside>".to_owned(),
                }),
            });
        }
        out
    }

    /// Pins the single holder accessor (`writer_of`, `lexical_writer_of`,
    /// `writer_unit_of`, `of_ref`, `RowHolders`, `definition_holders`,
    /// `closure_owner`, `closure_text_ctx`) across all holder shapes.
    #[test]
    fn wp484_accessor_resolves_all_holder_shapes() {
        let source = "\
namespace legacy {
  struct Tag {};
  void direct_val(Tag);
  void direct_ref(const Tag &);
  void proto_fn(void (*)(Tag));
  template <class T = Tag> struct TplDefault {};
  template <class T> void tpl_proto(void (*)(Tag)) {}
  inline auto lam_in_proto = [](void (*)(Tag)) {};
}
template void legacy::tpl_proto<legacy::Tag>(void (*)(legacy::Tag));
";
        let snippet =
            Snippet { files: &[("m.cpp", source)], main: "m.cpp", include: &[], std: "c++17" };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let ast = parsed.ast;
            let rows = collect_tag_rows(ast, parsed.sm);
            let on = |needle: &str| {
                let line = source.lines().position(|l| l.contains(needle)).unwrap() + 1;
                rows.iter().filter(|r| r.line == line).cloned().collect::<Vec<_>>()
            };
            let assert_same = |needle: &str, expect: &str| {
                let got = on(needle);
                assert_eq!(got.len(), 1, "{needle}: {got:?}");
                let e = Some(expect.to_owned());
                assert_eq!(
                    (&got[0].writer, &got[0].lexical, &got[0].unit, &got[0].holder),
                    (&e, &e, &e, &e)
                );
            };

            assert_same("void direct_val(Tag);", "legacy::direct_val(legacy::Tag)");
            assert_same("void direct_ref(const Tag &);", "legacy::direct_ref(const legacy::Tag &)");
            assert_same("void proto_fn(void (*)(Tag));", "legacy::proto_fn(void (*)(legacy::Tag))");
            assert_same("struct TplDefault", "legacy::TplDefault");

            let lam = on("lam_in_proto");
            assert_eq!(lam.len(), 1);
            assert_eq!(lam[0].holder.as_deref(), Some("legacy::lam_in_proto"));
            let mut cache = HolderCache::default();
            let lam_var = ast
                .decls
                .ids()
                .find(|&d| slip_digest::display_name(ast, d) == "legacy::lam_in_proto")
                .expect("lam_in_proto var");
            let closure = ast
                .decls
                .ids()
                .find(|&d| {
                    ast.closure_lambda(d).is_some()
                        && closure_owner(ast, &mut cache, d) == ClosureStep::Decl(lam_var)
                })
                .expect("closure owned by lam_in_proto");
            assert_eq!(closure_text_ctx(ast, &mut cache, closure), Some(lam_var));

            let expl = on("template void legacy::tpl_proto");
            assert!(!expl.is_empty(), "expected Tag refs in explicit instantiation");
            for r in expl {
                assert_eq!(r.writer, r.lexical);
                assert_eq!(r.unit, r.holder);
                assert_ne!(r.writer.as_deref(), Some("legacy::tpl_proto"));
            }
        })
        .unwrap();
    }

    /// Pins the closure-owner accessor (`closure_owner`, `closure_text_ctx`,
    /// `unit_holding`, and `HolderCache::parameter_carrier` template-parameter
    /// projection) across all three C++20 closure-in-parameter shapes (WP-484
    /// F1): default argument, nested function-pointer prototype (`decltype`),
    /// and default non-type template argument. Kills mutants MC, MD, and ME.
    #[test]
    fn wp484_accessor_resolves_closure_owners_in_params_and_templates() {
        let source = "\
namespace legacy {
struct Tag {};
inline int dflt(int x = [] { return 1; }()) { return x; }
void nested(void (*)(decltype([] { return Tag{}; }())));
template <int N = [] { return 1; }()> struct TP {};
}
";
        let snippet =
            Snippet { files: &[("m.cpp", source)], main: "m.cpp", include: &[], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let ast = parsed.ast;
            let sm = parsed.sm;
            let path = b"/src/m.cpp";
            let subject_path = |_| path.to_vec();
            let input =
                slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
            let keys = Keys::new(&input);
            let mut cache = HolderCache::default();
            let name = |d| slip_digest::display_name(ast, d);
            let line_of =
                |needle: &str| source.lines().position(|l| l.contains(needle)).unwrap() + 1;

            let expected = [
                (line_of("dflt"), "legacy::dflt(int)"),
                (line_of("nested"), "legacy::nested"),
                (line_of("struct TP"), "legacy::TP"),
            ];
            let mut seen = [false; 3];
            for d in ast.decls.ids() {
                if ast.closure_lambda(d).is_none() {
                    continue;
                }
                let line = sm.line_col(ast.decls.get(d).loc()).unwrap().line as usize;
                let Some(slot) = expected.iter().position(|(l, _)| *l == line) else {
                    continue;
                };
                seen[slot] = true;
                let want = expected[slot].1;
                let step = closure_owner(ast, &mut cache, d);
                assert!(
                    matches!(step, ClosureStep::Decl(x) if name(x).starts_with(want)),
                    "line {line}: closure_owner gave {step:?}, want Decl({want}...)"
                );
                let ctx = closure_text_ctx(ast, &mut cache, d);
                assert!(
                    ctx.is_some_and(|c| name(c).starts_with(want)),
                    "line {line}: closure_text_ctx gave {:?}, want {want}...",
                    ctx.map(name)
                );
                let unit = unit_holding(ast, &keys, &mut cache, d);
                assert!(
                    matches!(unit, Holder::Unit(u) if name(u).starts_with(want)),
                    "line {line}: unit_holding gave {unit:?}, want Unit({want}...)"
                );
            }
            assert_eq!(seen, [true; 3], "expected all three C++20 closure shapes to be exercised");
        })
        .unwrap();
    }

    /// WP-569 (`spec/landed/migrate/WP-569.md`): the unit each lambda's text is
    /// in. A closure is never the answer. For the lambdas Kiln records as the
    /// namespace's there is none, and no closure of theirs has a key to pin
    /// either: a `static_assert`, which no unit holds, and an enumeration's
    /// underlying type and an explicit instantiation's argument, which one does
    /// (`wp569_lambdas_kiln_gives_to_the_namespace_though_a_unit_holds_them`).
    #[test]
    fn wp569_text_unit_is_never_a_closure() {
        let source = "\
namespace legacy {
inline auto variable = [] { return 1; };
inline auto nested = [] { return [] { return 1; }; };
inline auto local = [] { struct Local {}; return Local(); };
enum Enumerator { e = [] { return 1; }() };
template <class T> concept Required = requires { [] { return T(); }(); };
static_assert([] { return true; }());
enum Underlying : decltype([] { return 1; }()) { u };
template <int N> struct Q {};
template struct Q<[] { return 1; }()>;
}
";
        let expected = [
            ("variable =", Some("legacy::variable")),
            ("nested =", Some("legacy::nested")),
            ("local =", Some("legacy::local")),
            ("enum Enumerator", Some("legacy::Enumerator")),
            ("concept Required", Some("legacy::Required")),
            ("static_assert", None),
            ("enum Underlying", None),
            ("template struct Q", None),
        ];
        let snippet =
            Snippet { files: &[("m.cpp", source)], main: "m.cpp", include: &[], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let (ast, sm) = (parsed.ast, parsed.sm);
            let subject_path = |_| b"/src/m.cpp".to_vec();
            let input =
                slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
            let mut keys = Keys::new(&input);
            let owned = slip_model::transform::Ownership {
                owned: vec![b"/src".to_vec()],
                readonly: vec![],
                rebuilt: vec![],
            };
            let mut files = FileCache::new(&owned, &subject_path);
            let mut cache = HolderCache::default();
            let mut seen = [false; 8];
            for d in ast.decls.ids() {
                let is_local = ast.decls.get(d).kind() == DeclKind::CXXRecord
                    && slip_digest::display_name(ast, d).ends_with("Local");
                if ast.closure_lambda(d).is_none() && !is_local {
                    continue;
                }
                let line = sm.line_col(ast.decls.get(d).loc()).unwrap().line as usize;
                let text = source.lines().nth(line - 1).unwrap();
                let slot = expected.iter().position(|(l, _)| text.contains(l)).unwrap();
                seen[slot] = true;
                let unit = text_unit(ast, &keys, &mut cache, d);
                let name = unit.map(|u| slip_digest::display_name(ast, u));
                assert_eq!(name.as_deref(), expected[slot].1, "{text}");
                if let Some(u) = unit {
                    assert_eq!(text_unit(ast, &keys, &mut cache, u), Some(u), "{text}");
                } else {
                    let closure = namespace_scope_unit(ast, &keys, d);
                    assert_eq!(unit_key(ast, sm, &mut keys, &mut files, closure), None, "{text}");
                }
            }
            assert_eq!(seen, [true; 8]);
        })
        .unwrap();
    }

    /// Forms where Kiln names the namespace for a lambda that a unit holds, and the unit
    /// it records for a name written there: the forms tested, not every one there is.
    /// `$` is the name and the lambda.
    const NAMESPACE_OWNED: &[(&str, Option<&str>)] = &[
        // An enumeration's underlying type and head.
        ("enum E1 : Int<$>::type { e1 };", Some("E1")),
        ("enum class E2 : Int<$>::type { e };", Some("E2")),
        ("enum E3 : Int<$>::type;", Some("E3")),
        ("enum class E4 : Int<$>::type;", Some("E4")),
        ("enum class Outer::E : Int<$>::type { e };", Some("Outer")),
        ("template <> enum class Of<int>::E : Int<$>::type { e };", Some("Of")),
        ("enum __attribute__((aligned($))) E5 { e5 };", Some("E5")),
        // A class head.
        ("struct alignas($) A1 { int v; };", Some("A1")),
        ("struct __attribute__((aligned($))) A2 { int v; };", Some("A2")),
        ("struct [[gnu::aligned($)]] A3 { int v; };", Some("A3")),
        ("struct alignas($) A4;", Some("A4")),
        ("union alignas($) A5 { int v; };", Some("A5")),
        ("struct alignas($) Outer::I { int v; };", Some("Outer")),
        ("template <class T> struct alignas($) Of<T>::I { int v; };", Some("Of")),
        ("template <> struct alignas($) Of<char> { int v; };", Some("Of")),
        ("struct [[clang::annotate(\"a\", $)]] A8 { int v; };", Some("A8")),
        ("extern \"C\" { struct alignas($) A6 { int v; }; }", Some("A6")),
        // The arguments of an explicit specialization of a class, and those in
        // the name of a member of one.
        ("template <> struct Q1<$> { int v; };", Some("Q1")),
        ("template <> struct Q2<$>;", Some("Q2")),
        ("template <> struct Q3<$>::I { int v; };", Some("Q3")),
        ("template <> enum class Q3<$>::E : int { e };", Some("Q3")),
        ("template <> template <> struct Q3<$>::R<3> { int v; };", Some("Q3")),
        // Those in the name of a member of an explicitly specialized class, defined
        // outside it.
        ("struct Q10<$>::I { int v; };", Some("Q10")),
        ("enum class Q10<$>::E : int { e };", Some("Q10")),
        ("union Q10<$>::U { int v; };", Some("Q10")),
        ("struct Q10<$>::O::J { int v; };", Some("Q10")),
        // An explicit instantiation, all but a function's parameters.
        ("template struct Q4<$>;", Some("Q4")),
        ("extern template struct Q5<$>;", Some("Q5")),
        ("template struct Q6<$>::I;", Some("Q6")),
        ("template struct __attribute__((annotate(\"a\", $))) Q7<1>;", Some("Q7")),
        ("template int f1<$>();", Some("f1")),
        ("extern template int f2<$>();", Some("f2")),
        ("template Arg<$> f3();", Some("f3")),
        ("template auto f4() -> Arg<$>;", Some("f4")),
        ("template int f5<4>() noexcept($ == 4);", Some("f5")),
        ("template __attribute__((annotate(\"a\", $))) int f6<4>();", Some("f6")),
        ("template int Q8<$>::m();", Some("Q8")),
        ("template int v1<$>;", Some("v1")),
        ("extern template int v2<$>;", Some("v2")),
        ("template Arg<$> v3<Arg<4>>;", Some("v3")),
        ("template int Q9<$>::m;", Some("Q9")),
        // Here the written name's record names the namespace as well.
        ("enum : Int<$>::type { e6 };", None),
        ("using A7 __attribute__((aligned($))) = int;", None),
        ("static union alignas($) { int au; };", None),
        ("enum __attribute__((aligned($))) { ue };", None),
    ];

    /// What [`NAMESPACE_OWNED`] names.
    const NAMESPACE_OWNED_SETUP: &str = "\
namespace legacy {
constexpr int k() { return 4; }
template <int N> struct Int { using type = int; };
template <int N> struct Arg {};
struct Outer { enum class E : int; struct I; };
template <class T> struct Of { enum class E : int; struct I; };
template <int N> struct Q1 {}; template <int N> struct Q2 {};
template <int N> struct Q3 { struct I; enum class E : int; template <int M> struct R {}; };
template <int N> struct Q4 {}; template <int N> struct Q5 {};
template <int N> struct Q6 { struct I {}; }; template <int N> struct Q7 {};
template <int N> struct Q8 { int m() { return N; } };
template <int N> struct Q9 { static inline int m = N; };
template <int N> struct Q10 {};
template <> struct Q10<4> { struct I; enum class E : int; union U; struct O { struct J; }; };
template <int N> int f1() { return N; }
template <int N> int f2() { return N; }
template <class T> T f3() { return {}; }
template <class T> auto f4() -> T { return {}; }
template <int N> int f5() noexcept(N == 4) { return N; }
template <int N> int f6() { return N; }
template <int N> inline int v1 = N;
template <int N> inline int v2 = N;
template <class T> inline T v3 = T();
";

    /// WP-569 (`spec/landed/migrate/WP-569.md`, "Kiln names the namespace"): in the
    /// forms of [`NAMESPACE_OWNED`] `closure_owner` gives the namespace (or the linkage
    /// block) for a lambda that a declaration holds. A name written beside the
    /// lambda shows the missing answer: Kiln records that declaration as the
    /// name's holder. In the forms with `None` the name's holder is the namespace too.
    /// A form that fails here has got its answer: move it to
    /// `wp569_text_unit_is_never_a_closure`, and see the `namespace_owned` tests
    /// of `migrate_run`.
    #[test]
    fn wp569_lambdas_kiln_gives_to_the_namespace_though_a_unit_holds_them() {
        let (forms, setup) = (NAMESPACE_OWNED, NAMESPACE_OWNED_SETUP);
        let first = setup.lines().count();
        let lines: Vec<String> =
            forms.iter().map(|(f, _)| f.replace('$', "k() + [] { return 0; }()")).collect();
        let source = format!("{setup}{}\n}}\n", lines.join("\n"));
        let snippet = Snippet {
            files: &[("m.cpp", source.as_str())],
            main: "m.cpp",
            include: &[],
            std: "c++20",
        };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let (ast, sm) = (parsed.ast, parsed.sm);
            let subject_path = |_| b"/src/m.cpp".to_vec();
            let input =
                slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
            let keys = Keys::new(&input);
            let mut cache = HolderCache::default();
            let slot = |loc| (sm.line_col(loc).unwrap().line as usize).checked_sub(first + 1);
            let mut lambdas = vec![0; forms.len()];
            let mut names = vec![0; forms.len()];
            for d in ast.decls.ids().filter(|&d| ast.closure_lambda(d).is_some()) {
                let i = slot(ast.decls.get(d).loc()).unwrap();
                lambdas[i] += 1;
                let step = closure_owner(ast, &mut cache, d);
                assert_eq!(step, ClosureStep::NamespaceOrBlock, "{}", lines[i]);
                assert_eq!(text_unit(ast, &keys, &mut cache, d), None, "{}", lines[i]);
            }
            for (id, row) in ast.written_refs.iter() {
                let is_k = |d| slip_digest::display_name(ast, d).starts_with("legacy::k(");
                let Some(i) = slot(row.range.lo).filter(|_| row.entity.is_some_and(is_k)) else {
                    continue;
                };
                names[i] += 1;
                let holder = of_ref(ast, &ast.written_refs, &keys, &mut cache, id);
                let found = match holder {
                    Holder::Unit(u) => Some(slip_digest::display_name(ast, u)),
                    Holder::Text | Holder::Outside => None,
                };
                let found = found.as_deref().map(|n| {
                    let n = n.trim_start_matches("legacy::");
                    &n[..n.find(['<', '(', ':']).unwrap_or(n.len())]
                });
                assert_eq!(found, forms[i].1, "{}: {holder:?}", lines[i]);
            }
            assert_eq!(lambdas, vec![1; forms.len()]);
            assert_eq!(names, vec![1; forms.len()]);
        })
        .unwrap();
    }

    /// Pins the Kiln fact `ResolvedOwner::Unattached` rests on (WP-484 F4):
    /// across explicit instantiation declarators, nested prototypes, default
    /// arguments, and function/member templates, every `ParmVar` produced by
    /// Kiln (and every `ParmVar` returned by `WrittenRefs::text_owner`) has a
    /// function as its `ctx()`, so `resolve()` resolves them to `Decl`, never
    /// `Unattached`.
    #[test]
    fn wp484_parm_var_ctx_is_always_function_including_explicit_instantiations() {
        let source = "\
namespace legacy {
struct Tag {};
void proto(void (*)(Tag));
inline int dflt(int x = 1) { return x; }
template <class T> void hi(void (*)(T)) {}
template <class T> void dir(T, Tag) {}
struct S { template <class T> void mem(void (*)(T), Tag) {} };
}
template void legacy::hi<legacy::Tag>(void (*)(legacy::Tag));
template void legacy::dir<int>(int, legacy::Tag);
template void legacy::S::mem<legacy::Tag>(void (*)(legacy::Tag), legacy::Tag);
";
        let snippet =
            Snippet { files: &[("m.cpp", source)], main: "m.cpp", include: &[], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |parsed| {
            assert_eq!(parsed.errors, 0, "{}", parsed.diagnostics);
            let ast = parsed.ast;
            let sm = parsed.sm;
            let refs = &ast.written_refs;
            let path = b"/src/m.cpp";
            let subject_path = |_| path.to_vec();
            let input = slip_digest::Input { ast, sm, subject_path: &subject_path, inclusions: None };
            let keys = Keys::new(&input);
            let mut cache = HolderCache::default();
            let name = |d| slip_digest::display_name(ast, d);

            let mut parm_count = 0usize;
            for d in ast.decls.ids() {
                if ast.decls.get(d).kind() != DeclKind::ParmVar {
                    continue;
                }
                let owner = refs.text_owner(d);
                if ast.decls.get(owner).kind() == DeclKind::ParmVar {
                    parm_count += 1;
                    let ctx = ast.decls.get(owner).ctx();
                    assert!(
                        ctx.is_some_and(|f| ast.decls.function(f).is_some()),
                        "ParmVar `{}` has non-function ctx {:?}",
                        name(owner),
                        ctx.map(|c| (name(c), ast.decls.get(c).kind()))
                    );
                }
            }
            assert!(parm_count >= 5, "expected ParmVars across declarations, got {parm_count}");

            let line_of = |needle: &str| source.lines().position(|l| l.contains(needle)).unwrap() + 1;
            let mut expl_refs = 0usize;
            for (id, row) in refs.iter() {
                if row.role != RefRole::Type
                    || row.entity.is_none_or(|e| name(e) != "legacy::Tag")
                {
                    continue;
                }
                let line = sm.line_col(row.range.lo).unwrap().line as usize;
                if line == line_of("template void legacy::hi")
                    || line == line_of("template void legacy::dir")
                    || line == line_of("template void legacy::S::mem")
                {
                    expl_refs += 1;
                    let resolved = resolve(ast, refs, &mut cache, row.enclosing);
                    assert!(
                        matches!(resolved, ResolvedOwner::Decl(_)),
                        "line {line}: explicit instantiation Tag ref resolved to {resolved:?}, expected Decl"
                    );
                    assert_eq!(
                        writer_of(ast, id, &mut cache),
                        lexical_writer_of(ast, id, &mut cache)
                    );
                    assert!(matches!(of_ref(ast, refs, &keys, &mut cache, id), Holder::Unit(_)));
                }
            }
            assert!(expl_refs >= 5, "expected Tag refs in explicit instantiations, got {expl_refs}");
        })
        .unwrap();
    }
}
