//! Definition and specialization routes to using-declaration shadows.

use kiln_ast::Ast;
use kiln_ast::written_refs::{SpecRefId, WrittenRefId};
use kiln_source::SourceManager;

pub use kiln_driver::{
    AdlUsingRoutes, NamespaceRename, UsingDeclarationBinding, UsingDeclarationRoutes,
    UsingRouteUnknown,
};

/// Look up the routes recorded for a written reference.
#[must_use]
pub fn written(
    ast: &Ast,
    sm: &SourceManager,
    id: WrittenRefId,
    rename: Option<NamespaceRename<'_>>,
) -> UsingDeclarationRoutes {
    kiln_driver::using_declaration_routes(ast, sm, id, rename)
}

/// Look up the routes recorded for a particular instantiation.
#[must_use]
pub fn specialized(
    ast: &Ast,
    sm: &SourceManager,
    id: SpecRefId,
    rename: Option<NamespaceRename<'_>>,
) -> UsingDeclarationRoutes {
    kiln_driver::spec_using_declaration_routes(ast, sm, id, rename)
}
