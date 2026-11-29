//! WP-176 independent review probes (untracked; deleted at the end).
#![allow(dead_code, unused_imports)]

mod common;

use std::path::{Path, PathBuf};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_kiln::kiln::source::Span;
use slip_kiln::written::{
    AssocSet, AssocSetResult, AssocUnknown, DetailedRef, FoundScope, LocalScope, Lookup, OperatorCallee, OperatorExpr,
    OperatorKind, Role, all_dependent_names, all_instances, all_written_refs, associated_set,
    associated_set_of_types, operator_exprs, written_refs,
};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn tree(name: &str) -> PathBuf {
    let dir = common::work_root().join("zz_review176b").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(&dir).unwrap()
}

fn observer(dir: &Path, argv: &[String]) -> Observer {
    Observer {
        id: Digest([17; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

fn options() -> ParseOptions<'static> {
    let mut o = ParseOptions::default();
    o.written = true;
    o
}

fn with_unit<R: Send>(name: &str, src: &str, f: impl FnOnce(&Unit<'_>) -> R + Send) -> R {
    let dir = tree(name);
    std::fs::write(dir.join("main.cpp"), src).unwrap();
    let argv: Vec<String> =
        ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
    let (shard, r) =
        parse_observer_with(&observer(&dir, &argv), Phase::Map, 1, options(), f).unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{name}: {:?}", shard.outcome);
    let _ = std::fs::remove_dir_all(&dir);
    r.expect("a parse happened")
}

fn span_text<'a>(u: &Unit<'_>, src: &'a str, span: Span) -> &'a str {
    let sm = u.sm();
    let (fl, lo) = sm.offset_of(sm.spelling_loc(span.lo)).expect("lo has a file");
    let (fh, hi) = sm.offset_of(sm.spelling_loc(span.hi)).expect("hi has a file");
    assert_eq!(Some(fl), u.main_file());
    assert_eq!(fl, fh);
    &src[lo as usize..hi as usize]
}

fn off(u: &Unit<'_>, loc: slip_kiln::kiln::source::Loc) -> usize {
    let sm = u.sm();
    sm.offset_of(sm.spelling_loc(loc)).expect("a file location").1 as usize
}

/// Finds a namespace by name at top level (primary context).
fn find_ns(u: &Unit<'_>, name: &str) -> DeclId {
    let ast = u.ast();
    let syms = ast.symbols();
    for raw in 1..=u32::try_from(ast.decls.len()).unwrap() {
        let id = DeclId::new(raw);
        let node = ast.decls.get(id);
        if node.kind() == DeclKind::Namespace
            && node.name().as_ident().is_some_and(|s| syms.as_str(s) == name)
        {
            return ast.primary_context(id);
        }
    }
    panic!("namespace `{name}` not found");
}

/// Finds a declaration of given kind and name (first declaration).
fn find_decl(u: &Unit<'_>, kind: DeclKind, name: &str) -> DeclId {
    let ast = u.ast();
    let syms = ast.symbols();
    for raw in 1..=u32::try_from(ast.decls.len()).unwrap() {
        let id = DeclId::new(raw);
        let node = ast.decls.get(id);
        if node.kind() == kind && node.name().as_ident().is_some_and(|s| syms.as_str(s) == name) {
            return ast.first(id);
        }
    }
    panic!("decl {kind:?} `{name}` not found");
}

/// Finds a variable's type by variable name.
fn var_type(u: &Unit<'_>, name: &str) -> QualType {
    let d = find_decl(u, DeclKind::Var, name);
    u.ast().decls.get(d).ty().expect("var has type")
}

/// Returns all `Role::Operator` detailed refs whose token text equals `tok`.
fn op_refs_with_text(u: &Unit<'_>, src: &str, tok: &str) -> Vec<DetailedRef> {
    all_written_refs(u)
        .into_iter()
        .filter(|r| r.role == Role::Operator && span_text(u, src, r.name) == tok)
        .collect()
}

/// Returns all walked `OperatorExpr`s whose operator token text equals `tok`.
fn walked_with_text(u: &Unit<'_>, src: &str, tok: &str) -> Vec<OperatorExpr> {
    operator_exprs(u).into_iter().filter(|o| span_text(u, src, o.op_range) == tok).collect()
}


fn ty_of_record(u: &Unit<'_>, name: &str) -> QualType {
    let d = find_decl(u, DeclKind::CXXRecord, name);
    u.ast().decls.get(d).ty().expect("record has type")
}

fn ns_names(u: &Unit<'_>, v: &[DeclId]) -> Vec<String> {
    let ast = u.ast();
    let syms = ast.symbols();
    v.iter()
        .map(|&d| {
            if d == ast.tu {
                "<tu>".to_owned()
            } else {
                ast.decls.get(d).name().as_ident().map(|s| syms.as_str(s).to_owned()).unwrap_or_else(|| format!("{d:?}"))
            }
        })
        .collect()
}
