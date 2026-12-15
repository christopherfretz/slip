//! WP-228 measurement only. Not part of the Verify verdict.
//! Collects already parsed external declarations using Kiln's ABI routines and
//! Slip's ordinary pre-image key space. The probe does not claim a complete ABI
//! graph: unmatched keys and unavailable or synthetic emissions stay visible.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use slip_kiln::kiln::abi::emission::{Emission, EmissionOpts, EmissionQuery, Emit, OnUse};
use slip_kiln::kiln::abi::mangle::{
    AnonIds, Structor, mangle_class_special, mangle_decl, mangle_structor,
};
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::{DeclId, linkage::Linkage};
use slip_model::Digest;
use slip_model::overlay::Overlay;
use slip_model::transform::{FileClass, Ownership};

use crate::Input;
use crate::query::Keys;
use crate::spelling::WalkInputs;

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn source(input: &Input<'_>, decl: DeclId) -> Vec<u8> {
    let loc = input.ast.decls.get(decl).loc();
    let loc = if loc.is_macro() { input.sm.expansion_span(loc).lo } else { loc };
    input.sm.offset_of(loc).map_or_else(Vec::new, |(f, _)| (input.subject_path)(f))
}

fn emission_state(emission: Emission) -> &'static str {
    match emission {
        Emission::Always(_) => "emits",
        Emission::OnUse(_) => "on-use",
        Emission::Elsewhere(_) => "elsewhere",
        Emission::Unknown(_) => "unknown",
        Emission::NoSymbol(_) => "none",
    }
}

pub fn write_side(
    dir: &Path,
    observer: Digest,
    side: &str,
    input: &Input<'_>,
    walk: &WalkInputs<'_>,
    files: Option<&Ownership>,
    overlay: Option<&Overlay>,
    (c, clang_compat): (bool, u32),
) -> std::io::Result<()> {
    let ast = input.ast;
    let emission_opts = EmissionOpts { c, clang_compat, ..EmissionOpts::default() };
    let mut keys = Keys::with_rules(
        input,
        walk.rules,
        walk.read_only,
        walk.existing,
        walk.existing_local,
        walk.existing_openings,
    );
    let mut anon = AnonIds::default().with_clang_compat(emission_opts.clang_compat);
    let emit = Emit::new(ast, emission_opts);
    let mut incomplete = BTreeMap::new();
    let mut out = String::new();
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.has(DeclFlags::DEPENDENT_CTX)
            || (ast.decls.function(d).is_none()
                && ast.decls.var(d).is_none()
                && ast.decls.record(d).is_none())
            || ast.first(d) != d
            || ast.linkage(d) != Linkage::External
        {
            continue;
        }
        let kind = node.kind();
        let mut definition =
            ast.definition(d).filter(|&def| ast.decls.get(def).misc().is_definition());
        let (family, emission) = if ast.decls.function(d).is_some() {
            let emission = ast.fn_emission(d, emission_opts);
            if matches!(emission, Emission::OnUse(OnUse::ImplicitInstantiation)) {
                definition = ast.definition(ast.function_pattern(d)).or(definition);
            }
            ("function", emission_state(emission))
        } else if ast.decls.var(d).is_some() && ast.described_template(d).is_none() {
            ("variable", if definition.is_some() { "definition" } else { "elsewhere" })
        } else if ast.decls.record(d).is_some() {
            let emission = ast.vtable_emission(d, emission_opts);
            if let Some(class) = definition
                && let Some((_key_function, key_definition)) = emit.key_function(class)
            {
                definition = key_definition;
            }
            ("vtable-group", emission_state(emission))
        } else {
            continue;
        };
        if emission == "none" {
            continue;
        }
        let decl_path = source(input, d);
        let definit = definition.map(|def| source(input, def)).unwrap_or_default();
        let key = match keys.key_id(d) {
            Ok(key) => key,
            Err(why) => {
                *incomplete.entry(format!("key/{family}/{why:?}")).or_insert(0u64) += 1;
                continue;
            }
        };
        let def_class = if definit.is_empty() {
            "missing"
        } else {
            match files.map(|f| f.class(&definit)) {
                Some(FileClass::Owned) => "owned",
                Some(FileClass::Rebuilt) => "rebuilt",
                Some(FileClass::ReadOnly) => "readonly",
                None => "unknown",
            }
        };
        let def_edited = match overlay {
            None => "-",
            Some(o) if o.files.iter().any(|f| f.path == definit && f.pre != f.post) => "yes",
            Some(_) => "no",
        };
        let mut row = |variant: &str, symbol: String, anon: &mut AnonIds| {
            let unmangleable = !anon.take_unmangleable().is_empty();
            let unlaid = !anon.take_unlaid_member_pointers().is_empty();
            let name = if unmangleable || unlaid || symbol.is_empty() {
                *incomplete.entry(format!("name/{family}")).or_default() += 1;
                String::new()
            } else {
                hex(symbol.as_bytes())
            };
            let _ = writeln!(
                out,
                "{key}\t{variant}\t{name}\t{emission}\t{def_class}\t{def_edited}\t{}\t{}",
                hex(&decl_path),
                hex(&definit),
            );
        };
        let symbol_decl = definition.filter(|&def| ast.first(def) == d).unwrap_or(d);
        if family == "vtable-group" {
            for (variant, prefix) in [("vtable", "_ZTV"), ("dynamic-typeinfo", "_ZTI")] {
                let mangled = mangle_class_special(ast, &mut anon, prefix, d);
                row(variant, mangled, &mut anon);
            }
        } else {
            let mangled = mangle_decl(ast, &mut anon, symbol_decl);
            row(family, mangled, &mut anon);
            if matches!(kind, DeclKind::CXXConstructor | DeclKind::CXXDestructor) {
                let base = mangle_structor(ast, &mut anon, symbol_decl, Structor::Base);
                row("structor-base", base, &mut anon);
            }
            if kind == DeclKind::CXXDestructor
                && ast
                    .redecls_of(d)
                    .any(|r| ast.decls.function(r).is_some_and(|f| f.spec.is_virtual()))
            {
                let deleting = mangle_structor(ast, &mut anon, symbol_decl, Structor::Deleting);
                row("structor-deleting", deleting, &mut anon);
            }
        }
    }
    for (cause, count) in incomplete {
        let _ = writeln!(out, "#\t{cause}\t{count}");
    }
    std::fs::write(dir.join(format!("{observer}.{side}.tsv")), out)
}
