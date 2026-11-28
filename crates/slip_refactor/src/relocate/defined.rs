//! Defined / declared-only raw fact writer (`FACT_KIND_DEFINED`, S2).
//!
//! Records, per file, which functions and variables with external linkage
//! under `--from` have a definition in that file (`defined`) versus only a
//! non-defining declaration (`declared_only`). Builtins, deleted, defaulted
//! and pure-virtual functions count as defined (`09-namespace-migration.md` §4 S2).

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, Defaulted, TemplLinkKind, VarStorage};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::linkage::Linkage;
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::migrate::{DefinedFact, MigrateRule};

use super::{enclosing_namespace_path, file_path_of_loc, is_synthetic_or_invalid};

pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> BTreeMap<Vec<u8>, DefinedFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut per_file: BTreeMap<Vec<u8>, (BTreeSet<Digest>, BTreeSet<Digest>)> = BTreeMap::new();

    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        // Skip template patterns (template definitions are instantiated from headers,
        // not externally defined in an unseen object file).
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        let kind = ast.decls.get(d).kind();
        let is_func = matches!(
            kind,
            DeclKind::Function
                | DeclKind::CXXMethod
                | DeclKind::CXXConstructor
                | DeclKind::CXXDestructor
                | DeclKind::CXXConversion
        );
        let is_var = kind == DeclKind::Var;
        if !is_func && !is_var {
            continue;
        }
        // Only external linkage entities under `--from` (09 §4 S2).
        if ast.linkage(d) != Linkage::External {
            continue;
        }
        if ast.decls.builtin_id(d).is_some() {
            continue;
        }
        let Some(ns_path) = enclosing_namespace_path(ast, d) else { continue };
        if !ns_path.starts_with(&rule.from) {
            continue;
        }
        let e = keys.entity(d);
        let Ok(key_id) = keys.key_id(e) else { continue };
        let loc = ast.decls.get(d).loc();
        let Some(file) = file_path_of_loc(sm, loc, subject_path) else { continue };

        let is_def =
            if is_func { is_func_defined_here(ast, d, e) } else { is_var_definition(ast, d) };

        let entry = per_file.entry(file).or_default();
        if is_def {
            entry.0.insert(key_id);
        } else {
            entry.1.insert(key_id);
        }
    }

    let mut out = BTreeMap::new();
    for (file, (defined, mut declared_only)) in per_file {
        // Within one file, a definition dominates a forward declaration.
        for k in &defined {
            declared_only.remove(k);
        }
        if !defined.is_empty() || !declared_only.is_empty() {
            out.insert(
                file,
                DefinedFact {
                    defined: defined.into_iter().collect(),
                    declared_only: declared_only.into_iter().collect(),
                },
            );
        }
    }
    out
}

fn is_func_defined_here(ast: &Ast, d: DeclId, e: DeclId) -> bool {
    if ast.definition(e) == Some(d) {
        return true;
    }
    let Some(f) = ast.decls.function(d) else { return false };
    f.body.is_some()
        || f.spec.is_deleted()
        || f.spec.defaulted() != Defaulted::No
        || f.spec.is_pure()
}

/// Mirrors `slip_digest/src/units.rs` `is_var_definition` ([basic.def]/2).
fn is_var_definition(ast: &Ast, d: DeclId) -> bool {
    let Some(v) = ast.decls.var(d) else { return false };
    let in_class = ast.decls.lexical_ctx(d).is_some_and(|c| ast.decls.record(c).is_some());
    if in_class {
        return v.spec.is_inline();
    }
    if ast.is_member_spec_declaration(d) {
        return false;
    }
    let is_extern = (ast.decls.is_single_line_linkage(d) || v.spec.storage() == VarStorage::Extern)
        && !ast.has_own_selectany(d);
    v.init.is_some() || !is_extern
}
