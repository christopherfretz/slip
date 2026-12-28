//! Which namespaces and classes a move touches, and so which argument-dependent
//! lookups that left some place unsearched are whole for it (`spec/migrate.md` §2.2,
//! kind 7, item (8)).
//!
//! Compilers do not search the same namespaces and classes for every call. Where
//! another one searches a place that Kiln did not, Kiln names the place. What that
//! compiler finds is then what Kiln recorded and the declarations of the name in the
//! places named. A move changes the second only in a place it touches: one that loses
//! or gets a declaration, or whose declarations it renames.

use std::cell::OnceCell;
use std::collections::HashSet;

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{AdlSet, AdlSetId, WrittenRefs};
use slip_kiln::whole_sets::{Incomplete, Whole, WholeSets as _};
use slip_model::migrate::MigrateRule;

use super::NsCache;

/// The places of one translation unit that a move by one rule touches. They are looked
/// for at the first question: few units have a lookup that asks.
pub(super) struct MovedPlaces<'u, 'c> {
    ast: &'u Ast,
    rule: &'c MigrateRule,
    touched: OnceCell<Touched>,
}

#[derive(Default)]
struct Touched {
    /// The namespaces at or under `from` or `to`, as primary contexts.
    under: HashSet<DeclId>,
    /// The namespaces a lookup names when it means one of `under` (an inline namespace
    /// is searched with the one around it), and those with a using-declaration for a
    /// function of `under`.
    namespaces: HashSet<DeclId>,
}

impl Touched {
    fn of(ast: &Ast, rule: &MigrateRule) -> Touched {
        let mut cache = NsCache::new(rule);
        let mut moves = |d| cache.under_from(ast, d) || cache.under_to(ast, d);
        let mut out = Touched::default();
        for d in ast.decls.ids() {
            match ast.decls.get(d).kind() {
                DeclKind::Namespace if moves(d) => {
                    let ns = ast.primary_context(d);
                    out.under.insert(ns);
                    out.namespaces.insert(ast.outermost_of_inline(ns));
                }
                // `using legacy::f;` becomes `using acme::f;`, and that also brings what
                // `acme` holds already.
                DeclKind::UsingShadow => {
                    let target = ast.strip_shadow(d);
                    let function = matches!(
                        ast.decls.get(target).kind(),
                        DeclKind::Function | DeclKind::FunctionTemplate
                    );
                    if function
                        && moves(target)
                        && let Some(ns) = namespace_of_member(ast, d)
                    {
                        out.namespaces.insert(ast.outermost_of_inline(ns));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// The namespace (or translation unit) `d` is a member of; `None` for a member of a
/// class and for what a function declares.
fn namespace_of_member(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let mut cur = ast.decls.get(d).ctx()?;
    while matches!(ast.decls.get(cur).kind(), DeclKind::LinkageSpec | DeclKind::Export) {
        cur = ast.decls.get(cur).ctx()?;
    }
    matches!(ast.decls.get(cur).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
        .then(|| ast.primary_context(cur))
}

impl<'u, 'c> MovedPlaces<'u, 'c> {
    pub(super) fn new(ast: &'u Ast, rule: &'c MigrateRule) -> MovedPlaces<'u, 'c> {
        MovedPlaces { ast, rule, touched: OnceCell::new() }
    }

    /// Whether the move can change what `place`, a namespace or a class that a lookup
    /// left unsearched, holds for that lookup. True for any other declaration.
    fn touches(&self, place: DeclId) -> bool {
        let touched = self.touched.get_or_init(|| Touched::of(self.ast, self.rule));
        match self.ast.decls.get(place).kind() {
            DeclKind::Namespace | DeclKind::TranslationUnit => touched.namespaces.contains(&place),
            DeclKind::CXXRecord
            | DeclKind::ClassTemplateSpecialization
            | DeclKind::ClassTemplatePartialSpecialization => {
                self.ast.innermost_namespace(place).is_none_or(|ns| touched.under.contains(&ns))
            }
            _ => true,
        }
    }

    /// The associated set `id`, if it is whole or lacks only what is in places that the
    /// move does not touch; else why not.
    pub(super) fn whole_for_move<'r>(
        &self,
        refs: &'r WrittenRefs,
        id: AdlSetId,
    ) -> Whole<&'r AdlSet> {
        let whole = refs.whole_adl(id);
        if whole != Err(Incomplete::Unsearched) {
            return whole;
        }
        match refs.adl_with_places(id) {
            Some((set, places)) if !places.iter().any(|&place| self.touches(place)) => Ok(set),
            _ => whole,
        }
    }
}
