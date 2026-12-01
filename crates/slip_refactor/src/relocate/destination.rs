//! Destination raw fact writer (`FACT_KIND_DESTINATION`, WP-193 fix round 2;
//! rewritten by WP-193 package K1 from the design revisit of 2026-11-30, §3).
//!
//! Two predicates, each read from Kiln's records; neither runs lookup in an
//! imagined program, reads macro state at a location or reads bytes:
//!
//! - **(a) Each prefix `to[..k]` resolves to exactly that namespace or to
//!   nothing**, in Kiln's namespace tables (`Ast::lookup_local`, walked from
//!   the translation unit one component at a time). An entry of the table
//!   that is not one namespace declared in the parent itself (a class, a
//!   typedef, a function, a namespace alias, a using-declaration, a second
//!   namespace, a namespace entered through an inline namespace, a hidden
//!   friend) is a `NotNamespace` row: the fold refuses the rule
//!   (`to_not_namespace`). A resolved prefix gives a `Namespace` or
//!   `InlineNamespace` row per declaration, with the entity's flag (the
//!   map's `inline_mismatch`).
//! - **(b) Anything else bearing a component the rename writes is an
//!   `Ambiguous` row** (`to_ambiguous`, which refuses every opening that would
//!   be renamed, pinning its movers): any declaration named like the
//!   component other than the namespace `to[..k]` itself, any dependent name
//!   Kiln's AST records with that name (an unqualified call looked up at
//!   instantiation, `acme(t)`, among them: re-check g's G-DEP), and any
//!   macro definition named so, by membership in Kiln's record with no
//!   liveness window ([`slip_kiln::openings::macro_clear`]); a record that
//!   cannot list every definition is an `Ambiguous` row too, with cause
//!   `kiln/macro-state`. The components the rename writes are those of `--to`
//!   past the parent of `--from`; the shared parent prefix is not written.
//!
//! What this replaces (the "destination emulator" of fix rounds 2 to 6): a
//! model of qualified and unqualified lookup over string paths (inline and
//! unnamed namespaces, using-directives and their reach, argument-dependent
//! lookup, block-scope declarations), translation-unit order (`tu_pos`) and
//! the macro definitions live at an opening (`macro_component_at`). The
//! predicates above refuse every shape those modelled and more; the cost is
//! over-refusal when a `--to` component's name is used for anything else,
//! which for a fresh root name is nothing.
//!
//! Read-only files are recorded too: a declaration in a dependency is exactly
//! the case the checks are for. A row whose declaration has no file is placed
//! at the start of the main file (only the fold's message reads its place).

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::ids::{DeclId, ExprId};
use slip_kiln::kiln::ast::lookup::LookupFlags;
use slip_kiln::kiln::ast::names::DeclName;
use slip_kiln::kiln::lex::Symbol;
use slip_kiln::kiln::source::Loc;
use slip_kiln::openings::{self, MacroClear};
use slip_model::migrate::{DestinationDecl, DestinationFact, DestinationKind, MigrateRule};

use super::FileCache;

/// What a declaration of kind `kind` is, for a person.
fn describe(kind: DeclKind) -> String {
    match kind {
        DeclKind::Namespace => "namespace".to_owned(),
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
        DeclKind::Field => "data member".to_owned(),
        DeclKind::IndirectField => "member of an anonymous union".to_owned(),
        other => format!("{other:?}"),
    }
}

/// The rows of one translation unit, by file path.
struct Rows<'u, 'c, 'p> {
    unit: &'u Unit<'u>,
    files: &'c mut FileCache<'p>,
    main: Vec<u8>,
    out: BTreeMap<Vec<u8>, BTreeSet<DestinationDecl>>,
}

impl Rows<'_, '_, '_> {
    /// Records a row at `loc` (its expansion location), or at the start of the
    /// main file when `loc` has no file with a path.
    fn push(&mut self, loc: Loc, depth: usize, kind: DestinationKind, what: String) {
        let sm = self.unit.sm();
        let at = if loc.is_valid() {
            let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
            sm.offset_of(exp)
                .and_then(|(file, off)| self.files.path(file).map(|p| (p.to_vec(), u64::from(off))))
        } else {
            None
        };
        let (path, offset) = at.unwrap_or_else(|| (self.main.clone(), 0));
        let row = DestinationDecl { depth: depth as u64, kind, offset, what };
        self.out.entry(path).or_default().insert(row);
    }
}

/// Predicate (a) for the prefix `to[..k]` in the namespace `parent`: the
/// namespace it resolves to (`Ok(None)`: nothing), or `Err` after recording
/// a `NotNamespace` row for every entry of Kiln's table that is not one
/// namespace declared in `parent` itself.
fn resolve(
    rows: &mut Rows<'_, '_, '_>,
    parent: DeclId,
    sym: Symbol,
    k: usize,
) -> Result<Option<DeclId>, ()> {
    let ast = rows.unit.ast();
    let found = ast.lookup_local(parent, DeclName::ident(sym));
    let mut namespace: Option<DeclId> = None;
    let mut others: Vec<(DeclId, String)> = Vec::new();
    for (x, flags) in found.iter_with_flags() {
        let kind = ast.decls.get(x).kind();
        if kind == DeclKind::Namespace && flags.is_empty() {
            let e = ast.first(x);
            match namespace {
                Some(n) if n != e => others.push((x, "second namespace".to_owned())),
                _ => namespace = Some(e),
            }
        } else if kind == DeclKind::Namespace && flags.contains(LookupFlags::VIA_INLINE) {
            others.push((x, "namespace reached through an inline namespace".to_owned()));
        } else {
            let mut what = describe(kind);
            if flags.contains(LookupFlags::ADL_ONLY) {
                what = format!("friend {what}");
            }
            others.push((x, what));
        }
    }
    if others.is_empty() {
        return Ok(namespace);
    }
    for (x, what) in others {
        let loc = ast.decls.get(x).loc();
        rows.push(loc, k, DestinationKind::NotNamespace, what);
    }
    Err(())
}

/// The name of a dependent expression Kiln records (an unqualified name
/// looked up at instantiation, a member of a dependent object, a name in a
/// dependent scope), or `None` for any other expression.
fn dependent_name(ast: &slip_kiln::kiln::ast::Ast, e: ExprId) -> Option<DeclName> {
    match ast.exprs.get(e).kind() {
        ExprKind::UnresolvedLookupExpr => Some(ast.unresolved_name(e)),
        ExprKind::CXXDependentScopeMemberExpr => Some(ast.dependent_member_name(e)),
        ExprKind::DependentScopeDeclRefExpr => Some(ast.dependent_scope_ref_name(e)),
        _ => None,
    }
}

pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    file_cache: &mut FileCache<'_>,
) -> Result<BTreeMap<Vec<u8>, DestinationFact>, String> {
    let ast = unit.ast();
    let main = unit.main_file().ok_or("unit has no main file")?;
    let main_path =
        file_cache.path(main).map(<[u8]>::to_vec).ok_or("the unit's main file has no path")?;
    let mut rows = Rows { unit, files: file_cache, main: main_path, out: BTreeMap::new() };

    let n = rule.to.len();
    // The interned symbol of each component of `--to`: one no identifier of the
    // unit spells names no declaration and no dependent name here.
    let syms: Vec<Option<Symbol>> = rule
        .to
        .iter()
        .map(|c| std::str::from_utf8(c).ok().and_then(|s| ast.symbols().get(s)))
        .collect();

    // (a) Each prefix resolves to exactly that namespace or to nothing.
    let mut dest: Vec<Option<DeclId>> = vec![None; n];
    let mut parent = Some(ast.tu);
    for k in 1..=n {
        let (Some(p), Some(sym)) = (parent, syms[k - 1]) else { break };
        parent = match resolve(&mut rows, p, sym, k) {
            Ok(Some(ns)) => {
                let inline = ast.decls.namespace(ns).is_some_and(NamespaceData::is_inline);
                let kind = if inline {
                    DestinationKind::InlineNamespace
                } else {
                    DestinationKind::Namespace
                };
                for r in ast.redecls_of(ns) {
                    rows.push(ast.decls.get(r).loc(), k, kind, "namespace".to_owned());
                }
                dest[k - 1] = Some(ns);
                Some(ns)
            }
            Ok(None) | Err(()) => None,
        };
    }

    // (b) Anything else bearing a component the rename writes.
    let first_written = rule.from.len() - 1;
    let written: Vec<(usize, Symbol)> =
        (first_written + 1..=n).filter_map(|k| syms[k - 1].map(|s| (k, s))).collect();
    if !written.is_empty() {
        for d in ast.decls.ids() {
            let node = ast.decls.get(d);
            let Some(sym) = node.name().as_ident() else { continue };
            for &(k, s) in &written {
                if s != sym {
                    continue;
                }
                let kind = node.kind();
                if kind == DeclKind::Namespace && dest[k - 1] == Some(ast.first(d)) {
                    continue;
                }
                rows.push(node.loc(), k, DestinationKind::Ambiguous, describe(kind));
            }
        }
        for i in 1..=ast.exprs.len() {
            let Ok(i) = u32::try_from(i) else { break };
            let e = ExprId::new(i);
            let Some(sym) = dependent_name(ast, e).and_then(DeclName::as_ident) else { continue };
            for &(k, s) in &written {
                if s == sym {
                    let loc = ast.exprs.get(e).loc();
                    rows.push(loc, k, DestinationKind::Ambiguous, "dependent name".to_owned());
                }
            }
        }
    }
    for k in first_written + 1..=n {
        match openings::macro_clear(unit.pp_record(), ast.symbols(), &rule.to[k - 1]) {
            MacroClear::Clear => {}
            MacroClear::Defined(hashes) => {
                for h in hashes {
                    rows.push(h, k, DestinationKind::Ambiguous, "macro".to_owned());
                }
            }
            MacroClear::Unknown(cause) => {
                let what = format!(
                    "possible macro, which the preprocessing record cannot rule out ({cause})"
                );
                rows.push(Loc::INVALID, k, DestinationKind::Ambiguous, what);
            }
        }
    }

    Ok(rows
        .out
        .into_iter()
        .map(|(file, decls)| {
            (file, DestinationFact { decls: decls.into_iter().collect(), openings: Vec::new() })
        })
        .collect())
}
