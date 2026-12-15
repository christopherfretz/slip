//! Diagnostic conversion of selected Slip units to pre-image Kiln identities.
use std::collections::BTreeSet;
use std::fmt::Write as _;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::definition_lookup::decl_identity_key;
use slip_model::Digest;

use crate::query::Keys;

#[derive(Debug, Default)]
pub struct Coverage {
    pub matched: BTreeSet<Digest>,
    pub unkeyable: BTreeSet<Digest>,
    pub keys: BTreeSet<String>,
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
        if ast.decl_extents.get(decl).is_none()
            || !ast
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
                coverage.unkeyable.insert(id);
            }
        }
    }
    coverage
}
