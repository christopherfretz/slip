//! Diagnostic conversion of selected Slip units to pre-image Kiln identities.
use std::collections::BTreeSet;
use std::fmt::Write as _;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::linkage::{LanguageLinkage, Linkage};
use slip_kiln::kiln::definition_lookup::decl_identity_key;
use slip_model::Digest;

use crate::query::Keys;

#[derive(Debug, Default)]
pub struct Coverage {
    pub matched: BTreeSet<Digest>,
    pub unkeyable: Vec<Unkeyable>,
    pub keys: BTreeSet<String>,
}

#[derive(Debug)]
pub struct Unkeyable {
    pub unit: Digest,
    pub file: Vec<u8>,
    pub lo: Option<u32>,
    pub hi: Option<u32>,
    pub kind: DeclKind,
    pub identity_kind: DeclKind,
    pub formal_linkage: Linkage,
    pub language_linkage: LanguageLinkage,
    pub in_anonymous_namespace: bool,
    pub macro_origin: bool,
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").expect("writing a string");
    }
    out
}

pub fn selected_keys(input: &crate::Input<'_>, movers: &BTreeSet<Digest>) -> Coverage {
    let ast = input.ast;
    let mut slip_keys = Keys::new(input);
    let mut seen = BTreeSet::new();
    let mut coverage = Coverage::default();
    for decl in ast.decls.ids() {
        // The fold moves written namespace-scope units. Do not expand a moved
        // class into its members or a template into its implicit instantiations.
        let Some(extent) = ast.decl_extents.get(decl) else { continue };
        if !ast
            .semantic_parent(decl)
            .is_some_and(|parent| ast.decls.get(parent).kind() == DeclKind::Namespace)
        {
            continue;
        }
        let entity = slip_keys.entity(decl);
        if !seen.insert(entity) {
            continue;
        }
        let Ok(id) = slip_keys.unit_id(entity) else { continue };
        if !movers.contains(&id) {
            continue;
        }
        coverage.matched.insert(id);
        let entity = ast.entity_key(ast.described_template(decl).unwrap_or(decl));
        match decl_identity_key(ast, input.sm, entity, None) {
            Some(key) => {
                coverage.keys.insert(hex(&key));
            }
            None => {
                let signature = ast.pattern_friend_declared(entity).unwrap_or(entity);
                let pattern =
                    ast.template_info(signature).and_then(|t| t.pattern).unwrap_or(signature);
                let span = if extent.name.lo.is_valid() { extent.name } else { extent.own };
                let sm = input.sm;
                let start = sm.offset_of(sm.expansion_loc(span.lo));
                let (file, lo, hi) = start.map_or_else(
                    || (Vec::new(), None, None),
                    |(file, lo)| {
                        let hi = sm
                            .offset_of(sm.expansion_loc(span.hi))
                            .filter(|(end_file, hi)| *end_file == file && *hi > lo)
                            .map(|(_, hi)| hi);
                        ((input.subject_path)(file), Some(lo), hi)
                    },
                );
                coverage.unkeyable.push(Unkeyable {
                    unit: id,
                    file,
                    lo,
                    hi,
                    kind: ast.decls.get(decl).kind(),
                    identity_kind: ast.decls.get(entity).kind(),
                    formal_linkage: ast.formal_linkage(pattern),
                    language_linkage: ast.language_linkage(pattern),
                    in_anonymous_namespace: ast.in_anonymous_namespace(entity),
                    macro_origin: span.lo.is_macro() || span.hi.is_macro(),
                });
            }
        }
    }
    coverage
}
