//! The declarations' names (§9.3, first row): every declaration the AST
//! names like the old name, from `written::decl_names`. A declaration of
//! a subject is a `replace` with a literal piece; one in a read-only file
//! sets `read_only` and is not claimed (§9.5); one of any other
//! entity is a `keep` (§4.2).

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::{DeclNameKind, DeclNameView};
use slip_kiln::kiln::ast::{Ast, DeclId, QualType};
use slip_kiln::sites::{Located, Reason};
use slip_model::edits::{Report, Severity, subject_flags};
use slip_model::transform::FileClass;

use super::{Ctx, Written};

/// The identifier the AST names declaration `d` by, as Kiln's symbol: its
/// own; for a constructor or a destructor its class's; for a deduction
/// guide its template's. `None` for an operator, a conversion function, a
/// literal operator and anything unnamed.
///
/// An inheriting constructor's using-declaration (`using B::B;`) is named
/// by Kiln as a constructor of the class that declares it, so it is given
/// that class's name, not the name written; a decision of the landed file.
pub(crate) fn name_of(ast: &Ast, d: DeclId) -> Option<&[u8]> {
    let name = ast.decls.get(d).name();
    let sym = match name.kind() {
        DeclNameKind::Identifier => name.as_ident()?,
        DeclNameKind::Constructor | DeclNameKind::Destructor => match ast.names.view(name) {
            DeclNameView::Constructor(class) | DeclNameView::Destructor(class) => {
                let class = ast.types.as_record(QualType::unqual(class))?;
                ast.decls.get(class).name().as_ident()?
            }
            _ => return None,
        },
        DeclNameKind::DeductionGuide => match ast.names.view(name) {
            DeclNameView::DeductionGuide(template) => ast.decls.get(template).name().as_ident()?,
            _ => return None,
        },
        DeclNameKind::Operator | DeclNameKind::Conversion | DeclNameKind::LiteralOperator => {
            return None;
        }
    };
    let text = ast.symbols().as_str(sym);
    (!text.is_empty()).then_some(text.as_bytes())
}

/// The class a constructor or a destructor `d` (or a constructor template)
/// belongs to; `None` for anything else, a using-declaration of
/// constructors (`using B::B;`) and its shadows included: the front end
/// names those as constructors of the class that declares them, and the name
/// written is another's ([`name_of`]).
pub(crate) fn special_member_class(ast: &Ast, d: DeclId) -> Option<DeclId> {
    let node = ast.decls.get(d);
    if !matches!(
        node.kind(),
        DeclKind::CXXConstructor | DeclKind::CXXDestructor | DeclKind::FunctionTemplate
    ) {
        return None;
    }
    match ast.names.view(node.name()) {
        DeclNameView::Constructor(class) | DeclNameView::Destructor(class) => {
            ast.types.as_record(QualType::unqual(class))
        }
        _ => None,
    }
}

/// `d` is a using-declaration of constructors: its name written is that of
/// the class it inherits from, which the written reference (role
/// `using-decl`) denotes, so `refs` claims it and nothing else does.
pub(crate) fn inherits_constructors(ast: &Ast, d: DeclId) -> bool {
    let node = ast.decls.get(d);
    node.name().kind() == DeclNameKind::Constructor
        && matches!(
            node.kind(),
            DeclKind::Using | DeclKind::UnresolvedUsingValue | DeclKind::UnresolvedUsingTypename
        )
}

/// Claims every declaration named like the old name that no hook settled.
pub(crate) fn claim(ctx: &mut Ctx<'_, '_, '_>) {
    let names = std::mem::take(&mut ctx.named.old);
    for d in &names {
        if ctx.settled.contains(&d.decl)
            || (ctx.asks_for_classes() && inherits_constructors(ctx.unit.ast(), d.decl))
        {
            continue;
        }
        let Some((id, _)) = super::subject_named(ctx, d.decl) else {
            ctx.claims.keep(&ctx.sites, d.name);
            continue;
        };
        if !ctx.asks_for_enumerations() && ctx.unit.ast().decls.get(d.decl).kind() == DeclKind::Enum
        {
            // It is a seed with `unsupported`: the refusal is of the kind of
            // the request, and this says which one takes it (WP-1065).
            ctx.claims.report(
                d.name,
                Report {
                    place: None,
                    severity: Severity::Note,
                    message: b"an enumeration is renamed under the kind `enum` alone".to_vec(),
                    attached: false,
                },
            );
        }
        match ctx.sites.name_token(d.name, ctx.old) {
            // In a file that is not owned: the flag, and no claim.
            Located::Refused { reason: Reason::NotOwned, .. } => {
                ctx.subjects.flag(id, subject_flags::READ_ONLY);
                continue;
            }
            // Refused for another reason first (a macro's body), at a
            // place in a read-only file: the flag, and the refusal too.
            Located::Refused { at: Some((f, ..)), .. }
                if ctx.sites.class(f) == FileClass::ReadOnly =>
            {
                ctx.subjects.flag(id, subject_flags::READ_ONLY);
            }
            _ => {}
        }
        ctx.claims.replace_declared(&ctx.sites, d.name, &[id], Written::Literal);
    }
    ctx.named.old = names;
}
