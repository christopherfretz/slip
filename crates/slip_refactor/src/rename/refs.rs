//! The written references (`spec/edits.md` §9.3, `docs/wp/WP-149.md`):
//! every entry of `written::written_refs` whose referent's origin the AST
//! names like the old name, decided by the role × target kind table with
//! no silent skip.
//!
//! - A reference to a subject in a role the table serves by editing is a
//!   `replace` with a spelled piece, `K` the key id of the referent's
//!   origin (`Claims::finish` joins it to a literal when `decls::claim`
//!   also claims the same token).
//! - `Role::UsingDecl` is served by `followers::using_declaration` (and
//!   `decls::claim` for non-relevant ones) on the matching
//!   `DeclNameKind::UsingDeclaration` row (§9.2, §9.3), because a
//!   using-declarator names an overload set and hidden shadows rather than
//!   the single declaration Kiln puts in `entity`. A `UsingDecl` entry
//!   whose span has no `UsingDeclaration` row in `ctx.named.old` is never
//!   silently skipped: if it denotes a subject it is refused
//!   `unsupported_role`, else kept.
//! - A reference to a subject in any role the table does not serve for
//!   that target kind is an explicit `refuse(unsupported_role)` at the
//!   name's place, with a `Severity::Note` report naming the role.
//! - A reference to anything that is not a subject is a `keep` (§4.2).
//!   `via_using` is `followers`' business: here the name denotes the
//!   referent.

use std::collections::HashSet;

use slip_kiln::kiln::source::Span;
use slip_kiln::written::{DeclNameKind, Role, WrittenRef};
use slip_model::edits::{Reason, Report, Severity};
use slip_model::keys::KeyKind;

use super::{Ctx, Written};

/// What the role × target kind table decides for a reference to a subject.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// Edit (`replace` with `Written::Spelled(id)`).
    Edit,
    /// Served by the `UsingDeclaration` follower row (`followers.rs`).
    UsingDecl,
    /// Refused (`Reason::UnsupportedRole` + `Severity::Note` naming role).
    Refuse,
}

/// The role × target kind table (`spec/edits.md` §9.3, WP-149 item 1).
/// Every `written::Role` is matched explicitly with no wildcard so a role
/// Kiln adds cannot compile undecided.
fn action(role: Role, kind: Option<KeyKind>) -> Action {
    let is_function = matches!(kind, Some(KeyKind::Function | KeyKind::FunctionTemplate));
    let is_variable = matches!(kind, Some(KeyKind::Variable | KeyKind::VariableTemplate));
    let is_fn_or_var = is_function || is_variable;
    let is_template = matches!(kind, Some(KeyKind::FunctionTemplate | KeyKind::VariableTemplate));
    match role {
        Role::Expr | Role::Member | Role::SpecTarget | Role::Redecl => {
            if is_fn_or_var {
                Action::Edit
            } else {
                Action::Refuse
            }
        }
        Role::Template => {
            if is_template {
                Action::Edit
            } else {
                Action::Refuse
            }
        }
        Role::Elaborated => {
            if is_function {
                Action::Edit
            } else {
                Action::Refuse
            }
        }
        Role::UsingDecl => Action::UsingDecl,
        // Not served for Function / Variable targets (§9.1 does not allow
        // types, namespaces, fields, concepts, or operators yet; `Operator`
        // and `UdSuffix` are also left out at `written::left_out`, WP-163).
        Role::Type
        | Role::Nns
        | Role::Base
        | Role::MemInit
        | Role::UsingDirective
        | Role::NamespaceAlias
        | Role::Concept
        | Role::Designator
        | Role::Operator
        | Role::UdSuffix => Action::Refuse,
    }
}

fn span_key(s: Span) -> (u32, u32) {
    (s.lo.to_raw(), s.hi.to_raw())
}

/// Claims `hits`, the references `target::seeds` kept.
pub(crate) fn claim(ctx: &mut Ctx<'_, '_, '_>, hits: &[WrittenRef]) {
    let using_spans: HashSet<(u32, u32)> = ctx
        .named
        .old
        .iter()
        .filter(|d| d.kind == DeclNameKind::UsingDeclaration)
        .map(|d| span_key(d.name))
        .collect();

    for r in hits {
        if r.role == Role::UsingDecl && using_spans.contains(&span_key(r.name)) {
            // Served by `followers::using_declaration` (or `decls::claim`
            // as `keep` when non-relevant): do not emit a conflicting
            // claim from the single `entity` Kiln puts on `UsingDecl`.
            continue;
        }
        let o = super::origin_of(ctx, r.referent);
        let Some(id) = ctx.subjects.of_decl(ctx.keys, o) else {
            ctx.claims.keep(&ctx.sites, r.name);
            continue;
        };
        let kind = ctx.keys.key(ctx.keys.entity(o)).ok().map(|k| k.kind);
        match action(r.role, kind) {
            Action::Edit => ctx.claims.replace(&ctx.sites, r.name, &[id], Written::Spelled(id)),
            Action::UsingDecl | Action::Refuse => {
                ctx.claims.refuse(&ctx.sites, r.name, &[id], Reason::UnsupportedRole);
                ctx.claims.report(
                    r.name,
                    Report {
                        place: None,
                        severity: Severity::Note,
                        message: format!(
                            "written reference role `{}` is not served by rename",
                            r.role.spelling()
                        )
                        .into_bytes(),
                        attached: false,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::written::Role;
    use slip_model::keys::KeyKind;

    use super::{Action, action};

    /// `spec/edits.md` §9.3 (WP-149 item 1): every Kiln `RefRole` is
    /// decided against Function, Variable, and non-§9.1 target kinds.
    #[test]
    fn wp149_role_table_covers_every_kiln_role() {
        let fn_kinds = [KeyKind::Function, KeyKind::FunctionTemplate];
        let var_kinds = [KeyKind::Variable, KeyKind::VariableTemplate];
        let other_kinds = [
            KeyKind::Field,
            KeyKind::Class,
            KeyKind::ClassTemplate,
            KeyKind::Enumeration,
            KeyKind::Enumerator,
            KeyKind::Alias,
            KeyKind::AliasTemplate,
            KeyKind::Namespace,
            KeyKind::NamespaceAlias,
            KeyKind::Concept,
        ];
        for role in Role::ALL {
            match role {
                Role::Expr | Role::Member | Role::SpecTarget | Role::Redecl => {
                    for k in fn_kinds.into_iter().chain(var_kinds) {
                        assert_eq!(action(role, Some(k)), Action::Edit, "{role:?} {k:?}");
                    }
                    for k in other_kinds {
                        assert_eq!(action(role, Some(k)), Action::Refuse, "{role:?} {k:?}");
                    }
                }
                Role::Template => {
                    assert_eq!(action(role, Some(KeyKind::FunctionTemplate)), Action::Edit);
                    assert_eq!(action(role, Some(KeyKind::VariableTemplate)), Action::Edit);
                    assert_eq!(action(role, Some(KeyKind::Function)), Action::Refuse);
                    assert_eq!(action(role, Some(KeyKind::Variable)), Action::Refuse);
                    for k in other_kinds {
                        assert_eq!(action(role, Some(k)), Action::Refuse, "{role:?} {k:?}");
                    }
                }
                Role::Elaborated => {
                    for k in fn_kinds {
                        assert_eq!(action(role, Some(k)), Action::Edit, "{role:?} {k:?}");
                    }
                    for k in var_kinds.into_iter().chain(other_kinds) {
                        assert_eq!(action(role, Some(k)), Action::Refuse, "{role:?} {k:?}");
                    }
                }
                Role::UsingDecl => {
                    for k in fn_kinds.into_iter().chain(var_kinds).chain(other_kinds) {
                        assert_eq!(action(role, Some(k)), Action::UsingDecl, "{role:?} {k:?}");
                    }
                }
                Role::Type
                | Role::Nns
                | Role::Base
                | Role::MemInit
                | Role::UsingDirective
                | Role::NamespaceAlias
                | Role::Concept
                | Role::Designator
                | Role::Operator
                | Role::UdSuffix => {
                    for k in fn_kinds.into_iter().chain(var_kinds).chain(other_kinds) {
                        assert_eq!(action(role, Some(k)), Action::Refuse, "{role:?} {k:?}");
                    }
                }
            }
            // Unknown / missing key kind never silently edits.
            assert_ne!(action(role, None), Action::Edit, "{role:?} None");
        }
    }
}
