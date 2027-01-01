//! `spec/edits.md` §9.5, the request's `free_in` (WP-943): the new name
//! must be free in the namespaces the request names, too. One observer says
//! which of them it declares and whether the new name is taken there, a
//! subject of its own or not; reduce refuses over all observers' answers.

use std::collections::BTreeSet;

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::kiln::source::{FileId, Span};
use slip_kiln::sites::Located;
use slip_model::edits::FreeIn;

use super::subjects::{entered, macros_named};
use super::{CTX_LIMIT, Ctx, decls, enclosing};

/// Where the new name was found, and what the note says of it.
pub(crate) struct Found {
    pub at: Option<(FileId, u64, u64)>,
    pub message: Vec<u8>,
}

/// This observer's answer; `None` when the request has no `free_in`. The
/// declarations are those `name_taken` is decided from (`ctx.named.new`)
/// and each `using enum` that introduces the name, and the scopes are those
/// they enter (`entered`: an inline namespace, a linkage specification and
/// an unscoped enumeration are seen through), read without a subject. One
/// place is given for each namespace: the first in unit order, a `using
/// enum` last.
pub(crate) fn answer(ctx: &Ctx<'_, '_, '_>) -> Option<(FreeIn, Vec<Found>)> {
    let wanted = &ctx.request.free_in;
    if wanted.is_empty() {
        return None;
    }
    let ast = ctx.unit.ast();
    let mut declared: BTreeSet<usize> = BTreeSet::new();
    let mut using_enums = Vec::new();
    for d in ast.decls.ids() {
        match ast.decls.get(d).kind() {
            DeclKind::Namespace => {
                declared.extend((0..wanted.len()).filter(|&i| is_named(ast, d, &wanted[i])));
            }
            DeclKind::UsingEnum if introduces(ast, d, ctx.new) => using_enums.push(d),
            _ => {}
        }
    }
    let mut found = Vec::new();
    let mut hit: BTreeSet<usize> = BTreeSet::new();
    let rows = ctx.named.new.iter().map(|d| (d.decl, place(ctx, d.name)));
    let using = using_enums.into_iter().map(|d| (d, using_enum_place(ctx, d)));
    for (d, at) in rows.chain(using) {
        for s in entered(ast, ctx.keys, d) {
            for (i, name) in wanted.iter().enumerate() {
                if !hit.contains(&i) && is_named(ast, s, name) {
                    hit.insert(i);
                    let mut message = quoted(ctx.new);
                    message.extend_from_slice(b" is declared in ");
                    message.extend_from_slice(&quoted(&name.join(&b"::"[..])));
                    message.extend_from_slice(b", where the request needs it free");
                    found.push(Found { at, message });
                }
            }
        }
    }
    let macros = macros_named(ctx.unit, ctx.new);
    if let Some(first) = macros.first() {
        let mut message = b"a macro named ".to_vec();
        message.extend_from_slice(&quoted(ctx.new));
        message.extend_from_slice(b" is defined, and the request needs the name free");
        found.push(Found { at: macro_place(ctx, *first), message });
    }
    let declared = declared.into_iter().map(|i| i as u64).collect();
    Some((FreeIn { declared, taken: !found.is_empty() }, found))
}

fn quoted(name: &[u8]) -> Vec<u8> {
    [b"`", name, b"`"].concat()
}

/// The range `sites` gives the name token, editable or not: the token of a
/// read-only header has one.
fn place(ctx: &Ctx<'_, '_, '_>, name: Span) -> Option<(FileId, u64, u64)> {
    match ctx.sites.name_token(name, ctx.new) {
        Located::At { file, lo, hi, .. } => Some((file, lo, hi)),
        Located::Refused { at, .. } => at,
    }
}

/// Whether the `using enum` declaration `d` introduces an enumerator named
/// `name`: it has a shadow for each, and no row of its own for any.
fn introduces(ast: &Ast, d: DeclId, name: &[u8]) -> bool {
    ast.using_shadows(d).any(|s| decls::name_of(ast, s) == Some(name))
}

/// The name of the enumeration as a `using enum` declaration writes it.
fn using_enum_place(ctx: &Ctx<'_, '_, '_>, d: DeclId) -> Option<(FileId, u64, u64)> {
    file_place(ctx.unit, ctx.unit.ast().decl_extents.get(d)?.name)
}

/// The name in its `#define`; `None` for a definition no file holds (the
/// command line's, a builtin one).
fn macro_place(ctx: &Ctx<'_, '_, '_>, name: Span) -> Option<(FileId, u64, u64)> {
    file_place(ctx.unit, name)
}

/// The range of the token `name`; `None` when no file holds it.
pub(super) fn file_place(unit: &Unit<'_>, name: Span) -> Option<(FileId, u64, u64)> {
    let sm = unit.sm();
    let (file, lo) = sm.offset_of(name.lo)?;
    let (end, hi) = sm.offset_of(name.hi)?;
    (file == end && lo < hi).then_some((file, u64::from(lo), u64::from(hi)))
}

/// Whether `d` is a namespace that `name` (outermost component first)
/// names from the global namespace: its own name is the last component,
/// and the enclosing namespaces are the others in order, an inline one
/// named or left out ([namespace.def]/7).
fn is_named(ast: &Ast, d: DeclId, name: &[Vec<u8>]) -> bool {
    let is = |d: DeclId, component: &[u8]| decls::name_of(ast, d) == Some(component);
    let Some((last, outer)) = name.split_last() else { return false };
    if ast.decls.get(d).kind() != DeclKind::Namespace || !is(d, last) {
        return false;
    }
    // How many components may still be to match, over the readings that
    // leave an inline namespace out and those that do not.
    let mut left: BTreeSet<usize> = BTreeSet::from([outer.len()]);
    let mut at = d;
    for _ in 0..CTX_LIMIT {
        let Some(up) = enclosing(ast, at) else { return false };
        if ast.decls.get(up).kind() == DeclKind::TranslationUnit {
            return left.contains(&0);
        }
        let inline = ast.decls.namespace(up).is_some_and(NamespaceData::is_inline);
        let mut next = BTreeSet::new();
        for k in left {
            if inline {
                next.insert(k);
            }
            if k > 0 && is(up, &outer[k - 1]) {
                next.insert(k - 1);
            }
        }
        if next.is_empty() {
            return false;
        }
        left = next;
        at = up;
    }
    false
}
