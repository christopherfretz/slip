//! Namespace openings as Kiln's records give them: the shared door of the
//! namespace migration's planners (design revisit of 2026-11-30, §5,
//! `slip_kiln::openings`; WP-193 package K1 and WP-194 fix round 5).
//!
//! Nothing here reads bytes or tokens. Where Kiln's records do not answer,
//! the answer is [`WrittenInline::Unknown`] with the name of the Kiln query
//! that would, and the caller refuses with that cause.

use kiln_ast::Ast;
use kiln_ast::decl::{DeclKind, NamespaceData};
use kiln_ast::ids::DeclId;

/// The Kiln query that answers [`WrittenInline::Unknown`]: a per-opening
/// written-`inline` record (Kiln WP-3850).
pub const WRITTEN_INLINE_QUERY: &str = "kiln/written-inline";

/// Whether a namespace opening wrote the keyword `inline` ([`written_inline`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenInline {
    /// The opening did not write `inline`.
    Plain,
    /// The opening wrote `inline`.
    Inline,
    /// Kiln's records do not say; the value names the Kiln query that would.
    Unknown(&'static str),
}

/// Whether the namespace declaration `opening` wrote `inline`, from Kiln's
/// records alone (the entity's inline flag and its first declaration):
///
/// - **the entity is not inline: [`WrittenInline::Plain`], by theorem.** Kiln
///   rejects `inline` on an extension of a non-inline namespace
///   (`sema_inline_namespace_mismatch`, `kiln_sema` `decl.rs`
///   `check_namespace_inline_mismatch`, [namespace.def.general]/3), and an
///   observer with errors fails the fold; a first declaration written
///   `inline` makes its entity inline;
/// - **the entity is inline and `opening` is its first declaration:
///   [`WrittenInline::Inline`].** An entity is inline only if its original
///   definition says so;
/// - **otherwise: [`WrittenInline::Unknown`]`(`[`WRITTEN_INLINE_QUERY`]`)`.**
///   An extension of an inline namespace may omit `inline`; Kiln does not
///   yet record which it did (Kiln WP-3850 removes this arm).
///
/// A declaration that is not a namespace is `Unknown` too.
pub fn written_inline(ast: &Ast, opening: DeclId) -> WrittenInline {
    if ast.decls.get(opening).kind() != DeclKind::Namespace {
        return WrittenInline::Unknown(WRITTEN_INLINE_QUERY);
    }
    let first = ast.first(opening);
    let entity_inline = ast.decls.namespace(first).is_some_and(NamespaceData::is_inline);
    if !entity_inline {
        WrittenInline::Plain
    } else if first == opening {
        WrittenInline::Inline
    } else {
        WrittenInline::Unknown(WRITTEN_INLINE_QUERY)
    }
}
