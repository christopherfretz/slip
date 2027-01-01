//! The written references (`spec/edits.md` §9.3, `docs/wp/WP-149.md`):
//! every entry of `written::written_refs` whose referent's origin the AST
//! names like the old name, decided by the role × target kind table with
//! no silent skip.
//!
//! - A reference to a subject in a role the table serves by editing is a
//!   `replace` with a spelled piece, `K` the key id of the referent's
//!   origin (`Claims::finish` joins it to a literal when `decls::claim`
//!   also claims the same token).
//! - `friend class X;` is a literal, as the name of any declaration is
//!   (WP-1101): in a reader in which the line is the first mention of `X`
//!   it declares the class, and has no reference.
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
use slip_kiln::written::{self, DeclNameKind, Role, WrittenRef};
use slip_model::edits::{Reason, Report, Severity};
use slip_model::keys::KeyKind;

use super::{Ctx, Written, decls};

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
/// `classes`, `namespaces`, `enumerations`: the request's kind allows one
/// (`Ctx::asks_for_classes`, `Ctx::asks_for_namespaces`,
/// `Ctx::asks_for_enumerations`).
fn action(
    role: Role,
    kind: Option<KeyKind>,
    classes: bool,
    namespaces: bool,
    enumerations: bool,
) -> Action {
    let is_function = matches!(kind, Some(KeyKind::Function | KeyKind::FunctionTemplate));
    let is_variable = matches!(kind, Some(KeyKind::Variable | KeyKind::VariableTemplate));
    let is_template = matches!(kind, Some(KeyKind::FunctionTemplate | KeyKind::VariableTemplate));
    let is_class = classes && kind == Some(KeyKind::Class);
    let is_namespace = namespaces && kind == Some(KeyKind::Namespace);
    let is_enumeration = enumerations && kind == Some(KeyKind::Enumeration);
    let edit = |served: bool| if served { Action::Edit } else { Action::Refuse };
    match role {
        // A class: `p->~T()` (`member`).
        Role::Expr | Role::Member | Role::SpecTarget => {
            edit(is_function || is_variable || is_class)
        }
        // `struct N::T {}`, `enum N::E : int {}` (WP-1065).
        Role::Redecl => edit(is_function || is_variable || is_class || is_enumeration),
        Role::Template => edit(is_template),
        Role::Elaborated => edit(is_function || is_class || is_enumeration),
        // A qualifier names a class (WP-944), a namespace (WP-998) or an
        // enumeration (WP-1065).
        Role::Nns => edit(is_class || is_namespace || is_enumeration),
        Role::Type => edit(is_class || is_enumeration),
        // The roles a class alone is named in (WP-944).
        Role::Base | Role::MemInit => edit(is_class),
        // The roles a namespace alone is named in (WP-998): the nominated
        // namespace of a directive, the target of an alias.
        Role::UsingDirective | Role::NamespaceAlias => edit(is_namespace),
        // `using enum E;` names the enumeration, and no overload set: no
        // follower row serves it, the reference does (WP-1065).
        // `using n::E;` has its row, and never comes here.
        Role::UsingDecl if is_enumeration => Action::Edit,
        Role::UsingDecl => Action::UsingDecl,
        // Not served: §9.1 does not allow fields, concepts,
        // labels or operators yet; `Operator` and `UdSuffix` are also left
        // out at `written::left_out`, WP-163; `Label` is a local entity from
        // Kiln WP-3688, WP-191).
        Role::Concept | Role::Designator | Role::Operator | Role::UdSuffix | Role::Label => {
            Action::Refuse
        }
    }
}

fn span_key(s: Span) -> (u32, u32) {
    (s.lo.to_raw(), s.hi.to_raw())
}

/// Claims `hits`, the references `target::seeds` kept.
pub(crate) fn claim(ctx: &mut Ctx<'_, '_, '_>, hits: &[WrittenRef]) {
    let classes = ctx.asks_for_classes();
    let namespaces = ctx.asks_for_namespaces();
    let enumerations = ctx.asks_for_enumerations();
    let ast = ctx.unit.ast();
    let using_spans: HashSet<(u32, u32)> = ctx
        .named
        .old
        .iter()
        .filter(|d| d.kind == DeclNameKind::UsingDeclaration)
        .filter(|d| !(classes && decls::inherits_constructors(ast, d.decl)))
        .map(|d| span_key(d.name))
        .collect();

    // Names written with a typedef or an alias of the class, which keep it:
    // the reference denotes the class's constructor or destructor (WP-944).
    let by_alias: HashSet<(u32, u32)> = if classes {
        let mut spans = written::destructors_by_alias(ctx.unit);
        spans.extend(
            written::decl_names(ctx.unit)
                .iter()
                .filter(|d| written::inherits_through_alias(ast, d.decl))
                .map(|d| span_key(d.name)),
        );
        spans
    } else {
        HashSet::new()
    };

    // `friend class X;` declares `X` in the reader in which it is the first
    // mention, where `decls::claim` claims it: one edit in every reader.
    let declaring: HashSet<(u32, u32)> =
        if classes { written::declaring_class_friends(ctx.unit) } else { HashSet::new() };

    for r in hits {
        if by_alias.contains(&span_key(r.name))
            && decls::special_member_class(ast, super::origin_of(ctx, r.referent)).is_some()
        {
            ctx.claims.keep(&ctx.sites, r.name);
            continue;
        }
        if r.role == Role::UsingDecl && using_spans.contains(&span_key(r.name)) {
            // Served by `followers::using_declaration` (or `decls::claim`
            // as `keep` when non-relevant): do not emit a conflicting
            // claim from the single `entity` Kiln puts on `UsingDecl`.
            continue;
        }
        let Some((id, written)) = super::subject_named(ctx, r.referent) else {
            ctx.claims.keep(&ctx.sites, r.name);
            continue;
        };
        // A constructor or a destructor named by its class's name: the
        // subject, and so the row of the table, is the class.
        let kind = if written == Written::Literal {
            Some(KeyKind::Class)
        } else {
            let o = super::origin_of(ctx, r.referent);
            ctx.keys.key(ctx.keys.entity(o)).ok().map(|k| k.kind)
        };
        // `using B::B;` names the class, and no overload set: no follower
        // row serves it, the reference does (WP-944).
        let action = match action(r.role, kind, classes, namespaces, enumerations) {
            Action::UsingDecl if classes && kind == Some(KeyKind::Class) => Action::Edit,
            a => a,
        };
        match action {
            Action::Edit => {
                let declares = kind == Some(KeyKind::Class)
                    && r.role == Role::Elaborated
                    && declaring.contains(&span_key(r.name));
                let written = if declares { Written::Literal } else { written };
                ctx.claims.replace(&ctx.sites, r.name, &[id], written);
            }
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
    use std::collections::HashSet;

    use slip_digest::query::Keys;
    use slip_kiln::ParseOptions;
    use slip_kiln::sites::Sites;
    use slip_kiln::tree::Tree;
    use slip_kiln::written::{DeclNameKind, Role, WrittenRef};
    use slip_model::edits::{Reason, Severity, Stance};
    use slip_model::keys::KeyKind;
    use slip_model::transform::{Dependent, Ownership, Rename, TargetKind};

    use super::{Action, action, claim};
    use crate::rename::{Claims, Ctx, Named, Subjects, target};

    /// `spec/edits.md` §9.3 (WP-149 item 1): every Kiln `RefRole` is
    /// decided against Function, Variable, and non-§9.1 target kinds.
    ///
    /// Two `Refuse` rows are defensive table entries unreachable from C++
    /// source and are labeled explicitly below so they are not read as
    /// runtime-tested decisions:
    /// - `Role::Template` on `KeyKind::Function` / `KeyKind::Variable`:
    ///   unreachable: Kiln never records `Role::Template` for a non-template.
    /// - `Role::Elaborated` on `KeyKind::Variable` / `KeyKind::VariableTemplate`:
    ///   unreachable: Kiln never records `Role::Elaborated` for a variable.
    #[test]
    fn wp149_role_table_covers_every_kiln_role() {
        let action = |role, kind, classes| action(role, kind, classes, false, false);
        let fn_kinds = [KeyKind::Function, KeyKind::FunctionTemplate];
        let var_kinds = [KeyKind::Variable, KeyKind::VariableTemplate];
        let other_kinds = [
            KeyKind::Field,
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
                        assert_eq!(action(role, Some(k), true), Action::Edit, "{role:?} {k:?}");
                    }
                    for k in other_kinds {
                        assert_eq!(action(role, Some(k), true), Action::Refuse, "{role:?} {k:?}");
                    }
                }
                Role::Template => {
                    assert_eq!(action(role, Some(KeyKind::FunctionTemplate), true), Action::Edit);
                    assert_eq!(action(role, Some(KeyKind::VariableTemplate), true), Action::Edit);
                    // Unreachable: Kiln never records `Role::Template` for a
                    // non-template function or variable (defensive `Refuse`).
                    assert_eq!(
                        action(role, Some(KeyKind::Function), true),
                        Action::Refuse,
                        "unreachable: Kiln never records Role::Template for a non-template Function"
                    );
                    assert_eq!(
                        action(role, Some(KeyKind::Variable), true),
                        Action::Refuse,
                        "unreachable: Kiln never records Role::Template for a non-template Variable"
                    );
                    for k in other_kinds {
                        assert_eq!(action(role, Some(k), true), Action::Refuse, "{role:?} {k:?}");
                    }
                }
                Role::Elaborated => {
                    for k in fn_kinds {
                        assert_eq!(action(role, Some(k), true), Action::Edit, "{role:?} {k:?}");
                    }
                    // Unreachable: Kiln never records `Role::Elaborated` for a
                    // variable or variable template (defensive `Refuse`).
                    for k in var_kinds {
                        assert_eq!(
                            action(role, Some(k), true),
                            Action::Refuse,
                            "unreachable: Kiln never records Role::Elaborated for a {k:?}"
                        );
                    }
                    for k in other_kinds {
                        assert_eq!(action(role, Some(k), true), Action::Refuse, "{role:?} {k:?}");
                    }
                }
                Role::UsingDecl => {
                    for k in fn_kinds.into_iter().chain(var_kinds).chain(other_kinds) {
                        assert_eq!(
                            action(role, Some(k), true),
                            Action::UsingDecl,
                            "{role:?} {k:?}"
                        );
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
                | Role::UdSuffix
                | Role::Label => {
                    for k in fn_kinds.into_iter().chain(var_kinds).chain(other_kinds) {
                        assert_eq!(action(role, Some(k), true), Action::Refuse, "{role:?} {k:?}");
                    }
                }
            }
            // Unknown / missing key kind never silently edits.
            assert_ne!(action(role, None, true), Action::Edit, "{role:?} None");
        }
    }

    /// WP-998: the roles a namespace is edited in, and every other refused;
    /// under a request of another kind, every one refused as before.
    #[test]
    fn wp998_role_table_of_a_namespace() {
        for role in Role::ALL {
            let edited = matches!(role, Role::Nns | Role::UsingDirective | Role::NamespaceAlias);
            let old = if role == Role::UsingDecl { Action::UsingDecl } else { Action::Refuse };
            let new = if edited { Action::Edit } else { old };
            assert_eq!(action(role, Some(KeyKind::Namespace), false, true, false), new, "{role:?}");
            assert_eq!(action(role, Some(KeyKind::Namespace), true, false, false), old, "{role:?}");
            // An alias is another entity, and so is everything else.
            assert_eq!(
                action(role, Some(KeyKind::NamespaceAlias), false, true, false),
                old,
                "{role:?}"
            );
        }
    }

    /// WP-944: the roles a class is edited in, and every other refused; under
    /// a request of an older kind, every one refused as before.
    #[test]
    fn wp944_role_table_of_a_class() {
        let edited = [
            Role::Expr,
            Role::Member,
            Role::SpecTarget,
            Role::Redecl,
            Role::Elaborated,
            Role::Type,
            Role::Nns,
            Role::Base,
            Role::MemInit,
        ];
        for role in Role::ALL {
            let (new, old) = if role == Role::UsingDecl {
                (Action::UsingDecl, Action::UsingDecl)
            } else if edited.contains(&role) {
                (Action::Edit, Action::Refuse)
            } else {
                (Action::Refuse, Action::Refuse)
            };
            assert_eq!(action(role, Some(KeyKind::Class), true, false, false), new, "{role:?}");
            assert_eq!(action(role, Some(KeyKind::Class), false, false, false), old, "{role:?}");
        }
    }

    /// WP-1065: the roles an enumeration is named in, under its own kind
    /// alone. Another request refuses them as before, and its kind serves no
    /// other target.
    #[test]
    fn wp1065_role_table_of_an_enumeration() {
        let edited = [Role::Type, Role::Nns, Role::Elaborated, Role::Redecl, Role::UsingDecl];
        for role in Role::ALL {
            let old = if role == Role::UsingDecl { Action::UsingDecl } else { Action::Refuse };
            let new = if edited.contains(&role) { Action::Edit } else { old };
            let of = |kind, enumerations: bool| {
                action(role, Some(kind), !enumerations, false, enumerations)
            };
            assert_eq!(of(KeyKind::Enumeration, true), new, "{role:?}");
            assert_eq!(of(KeyKind::Enumeration, false), old, "{role:?}");
            for kind in [KeyKind::Class, KeyKind::Enumerator, KeyKind::Alias, KeyKind::Namespace] {
                assert_eq!(of(kind, true), old, "{role:?} {kind:?}");
            }
        }
    }

    fn new_ctx<'a, 'k, 'r>(
        unit: &'a slip_kiln::Unit<'r>,
        keys: &'a mut Keys<'k>,
        ownership: &'a Ownership,
        request: &'a Rename,
    ) -> Ctx<'a, 'k, 'r> {
        Ctx {
            unit,
            keys,
            sites: Sites::new(unit, ownership),
            request,
            old: b"f",
            new: b"g",
            subjects: Subjects::default(),
            claims: Claims::new(b"f", b"g"),
            changed: Vec::new(),
            named: Named::default(),
            settled: HashSet::new(),
        }
    }

    /// WP-149 (Fix round 1, S3): `Role::UsingDecl` is delegated to
    /// `followers::using_declaration` only when a matching
    /// `DeclNameKind::UsingDeclaration` row covers its span; if a
    /// `Role::UsingDecl` arrives with no follower row, `refs::claim` fails
    /// closed with `Reason::UnsupportedRole` + a `Severity::Note` report
    /// naming `using-decl` (for a subject) or `keep` (for a non-subject),
    /// never silently skipping it.
    #[test]
    #[allow(clippy::too_many_lines, reason = "one fixture and its two synthesized rows")]
    fn wp149_using_decl_without_follower_row_refuses_unsupported_role() {
        let src = b"\
namespace a { int f(int x) { return x; } }
namespace c { int f(int x) { return x; } }
namespace b { using a::f; int u() { return f(1) + c::f(2); } }
";
        let work_dir = crate::case_scratch::Scratch::in_test_root_or("refs-using-decl", || {
            std::env::current_exe().unwrap().parent().unwrap().to_path_buf()
        })
        .unwrap();
        let tree = Tree::new(&work_dir, "refs-using-decl-fallback", &[("main.cpp", &src[..])])
            .expect("tree");
        let root = tree.root().to_str().unwrap().to_owned();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let mut opts = ParseOptions::default();
        opts.written = true;
        opts.pp_record = true;
        let ownership = Ownership { owned: vec![root.as_bytes().to_vec()], readonly: Vec::new() };
        let request = Rename {
            target: vec![b"a".to_vec(), b"f".to_vec()],
            kind: TargetKind::Function,
            new_name: b"g".to_vec(),
            dependent: Dependent::Leave,
            free_in: Vec::new(),
        };
        let (_, r) = tree
            .parse(&obs, &opts, |u| {
                assert_eq!(u.errors(), 0);
                let main = u.main_file().expect("main file");
                let subject = |p: &[u8]| p.to_vec();
                slip_digest::map::with_input(u, &subject, |input| {
                    let mut keys = Keys::new(input);

                    // 1) Real `Role::UsingDecl` WITH a matching `UsingDeclaration` row:
                    //    delegated to `followers::using_declaration` (no claim emitted here).
                    let real_using = {
                        let mut ctx = new_ctx(u, &mut keys, &ownership, &request);
                        let (hits, _) = target::seeds(&mut ctx);
                        let real_using = *hits
                            .iter()
                            .find(|r| r.role == Role::UsingDecl)
                            .expect("real UsingDecl hit for `using a::f;`");
                        assert!(ctx.named.old.iter().any(|d| {
                            d.kind == DeclNameKind::UsingDeclaration && d.name == real_using.name
                        }));
                        claim(&mut ctx, &[real_using]);
                        let sites = Sites::new(u, &ownership);
                        let (_, delegated_claims, _, delegated_reports) =
                            ctx.claims.finish(&|f| sites.file_ref(f), main).expect("finish");
                        assert!(delegated_claims.is_empty() && delegated_reports.is_empty());
                        real_using
                    };

                    // 2) Synthetic `Role::UsingDecl` pointing to a subject WITHOUT any
                    //    matching `UsingDeclaration` row: fails closed with
                    //    `refuse(unsupported_role)` + `Severity::Note` naming `using-decl`;
                    //    pointing to a non-subject (`c::f`): claimed `keep`.
                    let mut ctx = new_ctx(u, &mut keys, &ownership, &request);
                    let (hits, _) = target::seeds(&mut ctx);
                    let call_f = *hits.iter().find(|r| r.role == Role::Expr).expect("call f(1)");
                    let call_other = *hits
                        .iter()
                        .find(|r| r.role == Role::Expr && r.name != call_f.name)
                        .expect("call c::f(2)");
                    let synth = |at: WrittenRef, referent| WrittenRef {
                        role: Role::UsingDecl,
                        name: at.name,
                        first: at.name.lo,
                        referent,
                        global: false,
                        via_using: false,
                        lead: slip_kiln::written::Lead::First,
                        tilde: None,
                    };
                    claim(
                        &mut ctx,
                        &[
                            synth(call_f, real_using.referent),
                            synth(call_other, call_other.referent),
                        ],
                    );
                    let sites = Sites::new(u, &ownership);
                    let (_, claims, _, reports) =
                        ctx.claims.finish(&|f| sites.file_ref(f), main).expect("finish");
                    assert_eq!(claims.len(), 2, "expected refuse + keep: {claims:?}");
                    let refused = claims
                        .iter()
                        .find(|c| c.stance == Stance::Refuse)
                        .expect("subject UsingDecl without follower row must refuse");
                    assert_eq!(refused.reason, Reason::UnsupportedRole);
                    let kept = claims
                        .iter()
                        .find(|c| c.stance == Stance::Keep)
                        .expect("non-subject UsingDecl without follower row must keep");
                    assert_ne!((kept.lo, kept.hi), (refused.lo, refused.hi));
                    assert_eq!(reports.len(), 1, "expected one Note report: {reports:?}");
                    assert_eq!(reports[0].severity, Severity::Note);
                    assert_eq!(
                        reports[0].place.map(|p| (p.lo, p.hi)),
                        Some((refused.lo, refused.hi))
                    );
                    assert!(String::from_utf8_lossy(&reports[0].message).contains("`using-decl`"));
                })
                .expect("with_input");
            })
            .expect("parse");
        r.expect("parsed");
    }
}
