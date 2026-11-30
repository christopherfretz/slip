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
//! (`dep/acme.h`) is exactly the case the checks are for.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, EnumData, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_model::migrate::{DestinationDecl, DestinationFact, DestinationKind, MigrateRule};

use super::{FileCache, is_synthetic_or_invalid};

/// The scope a declaration is a member of, for name lookup: the namespace
/// path as written (`canonical`) and the path a qualified name sees it under
/// (`visible`, without inline and unnamed namespaces, whose members are found
/// in their parent). `None` for a declaration not at namespace scope.
struct Scope {
    canonical: Vec<Vec<u8>>,
    visible: Vec<Vec<u8>>,
}

fn scope_of(ast: &Ast, start: Option<DeclId>) -> Option<Scope> {
    let mut canonical: Vec<Vec<u8>> = Vec::new();
    let mut visible: Vec<Vec<u8>> = Vec::new();
    let mut cur = start;
    for _ in 0..256 {
        let x = cur?;
        let node = ast.decls.get(x);
        match node.kind() {
            DeclKind::TranslationUnit => {
                canonical.reverse();
                visible.reverse();
                return Some(Scope { canonical, visible });
            }
            DeclKind::LinkageSpec | DeclKind::Export => {}
            DeclKind::Namespace => {
                let data = ast.decls.namespace(x);
                let anonymous = data.is_some_and(|n| n.flags & NamespaceData::ANONYMOUS != 0)
                    || node.name().is_empty();
                let inline = data.is_some_and(NamespaceData::is_inline);
                if anonymous {
                    canonical.push(b"(anonymous)".to_vec());
                } else {
                    let mut s = String::new();
                    ast.write_decl_name(x, false, &mut s);
                    let seg = s.into_bytes();
                    if !inline {
                        visible.push(seg.clone());
                    }
                    canonical.push(seg);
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

pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, DestinationFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out: BTreeMap<Vec<u8>, BTreeSet<DestinationDecl>> = BTreeMap::new();

    // The interned symbol of each component of `--to`; a component that no
    // identifier of the TU spells names nothing here.
    let syms: Vec<_> = rule
        .to
        .iter()
        .map(|c| std::str::from_utf8(c).ok().and_then(|s| ast.symbols().get(s)))
        .collect();
    if syms.iter().all(Option::is_none) {
        return BTreeMap::new();
    }

    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        let kind = node.kind();
        if !declares_a_name(kind) || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let Some(sym) = node.name().as_ident() else { continue };
        let depths: Vec<usize> = (1..=syms.len()).filter(|&k| syms[k - 1] == Some(sym)).collect();
        if depths.is_empty() {
            continue;
        }
        // An unscoped enumerator is a member of the enumeration's scope's
        // namespace too ([dcl.enum]/11); a scoped one is not.
        let start = if kind == DeclKind::EnumConstant {
            let Some(en) = node.ctx() else { continue };
            if ast.decls.enumeration(en).is_none_or(EnumData::is_scoped) {
                continue;
            }
            ast.decls.get(en).ctx()
        } else {
            node.ctx()
        };
        let Some(scope) = scope_of(ast, start) else { continue };
        let loc = node.loc();
        if !loc.is_valid() {
            continue;
        }
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let Some((file, off)) = sm.offset_of(exp) else { continue };
        let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };

        for k in depths {
            let parent = &rule.to[..k - 1];
            let entry = if kind == DeclKind::Namespace {
                if scope.canonical == parent {
                    let first = ast.first(d);
                    let inline = ast.decls.namespace(first).is_some_and(NamespaceData::is_inline);
                    let kind = if inline {
                        DestinationKind::InlineNamespace
                    } else {
                        DestinationKind::Namespace
                    };
                    DestinationDecl {
                        depth: k as u64,
                        kind,
                        offset: u64::from(off),
                        what: "namespace".to_owned(),
                    }
                } else if scope.visible == parent {
                    // `namespace acme {` in the parent would extend this namespace
                    // ([namespace.def.general]/2 searches the inline namespace set).
                    DestinationDecl {
                        depth: k as u64,
                        kind: DestinationKind::NotNamespace,
                        offset: u64::from(off),
                        what: "namespace reached through an inline or unnamed namespace".to_owned(),
                    }
                } else {
                    continue;
                }
            } else if scope.visible == parent {
                DestinationDecl {
                    depth: k as u64,
                    kind: DestinationKind::NotNamespace,
                    offset: u64::from(off),
                    what: describe(kind),
                }
            } else {
                continue;
            };
            out.entry(path.clone()).or_default().insert(entry);
        }
    }

    out.into_iter()
        .map(|(file, decls)| (file, DestinationFact { decls: decls.into_iter().collect() }))
        .collect()
}
