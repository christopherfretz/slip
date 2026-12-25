//! WP-176 — operators in the written-reference adapter, found-in scopes,
//! and associated sets from operand types (`docs/wp/WP-176.md`,
//! `docs/design/09-namespace-migration.md` §6.1, §6.2 rule R6b).

mod common;

use std::collections::HashMap;
use std::path::Path;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::OverloadedOperator as OO;
use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_kiln::kiln::source::{Loc, Span};
use slip_kiln::written::{
    AssocSet, AssocSetResult, AssocUnknown, CAUSE_NO_KILN_ROW, CAUSE_UNWALKED_SPEC_ROW,
    DetailedRef, DirectivePath, FoundScope, LocalScope, Lookup, OperatorCallee, OperatorExpr,
    OperatorKind, Role, all_dependent_names, all_instances, all_written_refs, associated_set,
    associated_set_of_types, operator_exprs, written_refs,
};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn tree(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::from_root(common::work_root, &format!("written_operators-{name}"))
        .unwrap()
        .canonicalized()
        .unwrap()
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

fn with_files<R: Send>(
    name: &str,
    files: &[(&str, &str)],
    f: impl FnOnce(&Unit<'_>) -> R + Send,
) -> R {
    let dir = tree(name);
    for &(rel, contents) in files {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, contents).unwrap();
    }
    let argv: Vec<String> =
        ["clang++", "-std=c++20", "-I.", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
    let (shard, r) =
        parse_observer_with(&observer(&dir, &argv), Phase::Map, 1, options(), f).unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{name}: {:?}", shard.outcome);
    let _ = std::fs::remove_dir_all(&dir);
    r.expect("a parse happened")
}

fn with_unit<R: Send>(name: &str, src: &str, f: impl FnOnce(&Unit<'_>) -> R + Send) -> R {
    with_files(name, &[("main.cpp", src)], f)
}

fn any_span_text(u: &Unit<'_>, span: Span) -> String {
    let sm = u.sm();
    let (fl, lo) = sm.offset_of(sm.spelling_loc(span.lo)).expect("lo has a file");
    let (fh, hi) = sm.offset_of(sm.spelling_loc(span.hi)).expect("hi has a file");
    assert_eq!(fl, fh);
    sm.text(fl)[lo as usize..hi as usize].to_owned()
}

fn span_text<'a>(u: &Unit<'_>, src: &'a str, span: Span) -> &'a str {
    let sm = u.sm();
    let (fl, lo) = sm.offset_of(sm.spelling_loc(span.lo)).expect("lo has a file");
    let (fh, hi) = sm.offset_of(sm.spelling_loc(span.hi)).expect("hi has a file");
    assert_eq!(Some(fl), u.main_file());
    assert_eq!(fl, fh);
    &src[lo as usize..hi as usize]
}

fn off(u: &Unit<'_>, loc: Loc) -> usize {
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

/// Kiln's associated set of the row `r`, which it does not mark as not whole.
fn whole_adl(r: &DetailedRef) -> &AssocSet {
    r.adl.as_ref().and_then(AssocSetResult::as_known).expect("a whole associated set")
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

/// Test-local linear O(N) agreement checker using only the public API
/// (`operator_exprs`, `all_written_refs`, and Kiln `SpecRef` rows; WP-191 SF4).
fn check_walk_agrees_with_kiln(unit: &Unit<'_>) -> Vec<String> {
    let walked = operator_exprs(unit);
    let mut mismatches = Vec::new();
    check_main_walk_agrees(unit, &walked, &mut mismatches);
    check_spec_walk_agrees(unit, &walked, &mut mismatches);
    mismatches
}

fn check_main_walk_agrees(unit: &Unit<'_>, walked: &[OperatorExpr], mismatches: &mut Vec<String>) {
    let refs = all_written_refs(unit);
    let ast = unit.ast();
    let mut kiln_by_lo: HashMap<Loc, Vec<&DetailedRef>> = HashMap::new();
    let mut kiln_ops: Vec<&DetailedRef> = Vec::new();
    for r in &refs {
        if r.role == Role::Operator {
            kiln_ops.push(r);
            kiln_by_lo.entry(r.name.lo).or_default().push(r);
        }
    }

    let mut walked_by_lo: HashMap<Loc, Vec<&OperatorExpr>> = HashMap::new();
    for op in walked.iter().filter(|o| o.spec.is_none()) {
        match op.callee {
            OperatorCallee::Function {
                decl,
                how,
                udir_path,
                found_in,
                using_shadow,
                rewritten,
                reversed,
            } => {
                walked_by_lo.entry(op.op_range.lo).or_default().push(op);
                let hit = kiln_by_lo.get(&op.op_range.lo).is_some_and(|rows| {
                    rows.iter().any(|r| {
                        r.name == op.op_range
                            && r.referent == decl
                            && r.how == how
                            && r.udir_path == udir_path
                            && r.found_in == found_in
                            && r.using_shadow == using_shadow
                            && r.rewritten == rewritten
                            && r.reversed == reversed
                    })
                });
                if !hit {
                    mismatches.push(format!(
                        "walked operator {:?} at {:?} naming {:?} has no matching Kiln row",
                        op.kind, op.op_range, decl
                    ));
                }
            }
            OperatorCallee::Builtin => {
                if let Some(rows) = kiln_by_lo.get(&op.op_range.lo)
                    && let Some(r) = rows.first()
                {
                    mismatches.push(format!(
                        "walked built-in {:?} at {:?} conflicts with Kiln row naming {:?}",
                        op.kind, op.op_range, r.referent
                    ));
                }
            }
            OperatorCallee::Dependent => {}
            OperatorCallee::Unknown(cause) => {
                mismatches.push(format!(
                    "walked operator {:?} at {:?} failed closed with Unknown({cause:?})",
                    op.kind, op.op_range
                ));
            }
        }
    }

    for r in kiln_ops {
        let is_alloc = matches!(
            ast.decls.get(r.referent).name().as_operator(),
            Some(OO::New | OO::ArrayNew | OO::Delete | OO::ArrayDelete)
        );
        if is_alloc {
            continue;
        }
        let hit = walked_by_lo.get(&r.name.lo).is_some_and(|ops| {
            ops.iter().any(|op| {
                matches!(
                    op.callee,
                    OperatorCallee::Function { decl, rewritten, reversed, .. }
                        if decl == r.referent
                            && op.op_range == r.name
                            && rewritten == r.rewritten
                            && reversed == r.reversed
                )
            })
        });
        if !hit {
            mismatches.push(format!(
                "Kiln Role::Operator row at {:?} naming {:?} was not yielded by operator_exprs",
                r.name, r.referent
            ));
        }
    }
}

fn check_spec_walk_agrees(unit: &Unit<'_>, walked: &[OperatorExpr], mismatches: &mut Vec<String>) {
    use slip_kiln::kiln::ast::written_refs::{REF_REVERSED, REF_REWRITTEN, RefRole, SPEC_BUILTIN};
    let ast = unit.ast();
    let table = &ast.written_refs;
    let mut spec_ops_by_key: HashMap<(DeclId, Loc), Vec<_>> = HashMap::new();
    let mut spec_builtins_by_key: HashMap<(DeclId, Loc), Vec<_>> = HashMap::new();
    for (_, r) in table.specs() {
        let entry = table.get(r.entry);
        if entry.role != RefRole::Operator {
            continue;
        }
        if r.flags & SPEC_BUILTIN != 0 {
            spec_builtins_by_key
                .entry((r.spec, entry.range.lo))
                .or_default()
                .push((entry.range, r));
        } else if r.entity.is_some() {
            spec_ops_by_key.entry((r.spec, entry.range.lo)).or_default().push((entry.range, r));
        }
    }

    let mut walked_spec_by_key: HashMap<(DeclId, Loc), Vec<&OperatorExpr>> = HashMap::new();
    for op in walked {
        let Some(spec) = op.spec else { continue };
        walked_spec_by_key.entry((spec, op.op_range.lo)).or_default().push(op);
        match op.callee {
            OperatorCallee::Function { decl, how, udir_path, rewritten, reversed, .. } => {
                let hit = spec_ops_by_key.get(&(spec, op.op_range.lo)).is_some_and(|rows| {
                    rows.iter().any(|(range, r)| {
                        *range == op.op_range
                            && r.entity == Some(decl)
                            && r.how == how
                            && DirectivePath::from_kiln(ast.spec_udir_path_status(r)) == udir_path
                            && (r.flags & REF_REWRITTEN != 0) == rewritten
                            && (r.flags & REF_REVERSED != 0) == reversed
                    })
                });
                if !hit {
                    mismatches.push(format!(
                        "walked spec operator {:?} at {:?} (spec={spec:?}) naming {decl:?} has no matching Kiln SpecRef row",
                        op.kind, op.op_range
                    ));
                }
            }
            OperatorCallee::Builtin => {
                let hit = spec_builtins_by_key
                    .get(&(spec, op.op_range.lo))
                    .is_some_and(|rows| rows.iter().any(|(range, _)| *range == op.op_range));
                if !hit {
                    mismatches.push(format!(
                        "walked spec built-in {:?} at {:?} (spec={spec:?}) has no matching Kiln SPEC_BUILTIN row",
                        op.kind, op.op_range
                    ));
                }
            }
            OperatorCallee::Dependent => {}
            OperatorCallee::Unknown(cause) => {
                mismatches.push(format!(
                    "walked spec operator {:?} at {:?} (spec={spec:?}) failed closed with Unknown({cause:?})",
                    op.kind, op.op_range
                ));
            }
        }
    }

    check_spec_walk_agrees_reverse(
        ast,
        &spec_ops_by_key,
        &spec_builtins_by_key,
        &walked_spec_by_key,
        mismatches,
    );
}

fn check_spec_walk_agrees_reverse(
    ast: &slip_kiln::kiln::ast::Ast,
    spec_ops_by_key: &HashMap<
        (DeclId, Loc),
        Vec<(Span, &slip_kiln::kiln::ast::written_refs::SpecRef)>,
    >,
    spec_builtins_by_key: &HashMap<
        (DeclId, Loc),
        Vec<(Span, &slip_kiln::kiln::ast::written_refs::SpecRef)>,
    >,
    walked_spec_by_key: &HashMap<(DeclId, Loc), Vec<&OperatorExpr>>,
    mismatches: &mut Vec<String>,
) {
    use slip_kiln::kiln::ast::written_refs::{REF_REVERSED, REF_REWRITTEN};
    for ((spec, lo), rows) in spec_ops_by_key {
        for (range, r) in rows {
            let entity = r.entity.unwrap();
            let is_alloc = matches!(
                ast.decls.get(entity).name().as_operator(),
                Some(OO::New | OO::ArrayNew | OO::Delete | OO::ArrayDelete)
            );
            if is_alloc {
                continue;
            }
            let hit = walked_spec_by_key.get(&(*spec, *lo)).is_some_and(|ops| {
                ops.iter().any(|op| {
                    matches!(
                        op.callee,
                        OperatorCallee::Function { decl, rewritten, reversed, .. }
                            if decl == entity
                                && op.op_range == *range
                                && rewritten == (r.flags & REF_REWRITTEN != 0)
                                && reversed == (r.flags & REF_REVERSED != 0)
                    )
                })
            });
            if !hit {
                mismatches.push(format!(
                    "Kiln SpecRef Role::Operator row at {range:?} (spec={spec:?}) naming {entity:?} was not yielded by operator_exprs"
                ));
            }
        }
    }
    for ((spec, lo), rows) in spec_builtins_by_key {
        for (range, r) in rows {
            if r.adl.is_none() {
                continue;
            }
            let hit = walked_spec_by_key.get(&(*spec, *lo)).is_some_and(|ops| {
                ops.iter().any(|op| op.callee == OperatorCallee::Builtin && op.op_range == *range)
            });
            if !hit {
                mismatches.push(format!(
                    "Kiln SpecRef SPEC_BUILTIN row at {range:?} (spec={spec:?}) was not yielded by operator_exprs"
                ));
            }
        }
    }
}

/// Normalises an [`AssocSet`] into sorted `(namespaces, classes, enums)` for
/// order-independent set comparison.
fn sorted_assoc(s: &AssocSet) -> (Vec<DeclId>, Vec<DeclId>, Vec<DeclId>) {
    let mut ns = s.namespaces.clone();
    let mut cls = s.classes.clone();
    let mut en = s.enums.clone();
    ns.sort_by_key(|d| d.index());
    cls.sort_by_key(|d| d.index());
    en.sort_by_key(|d| d.index());
    (ns, cls, en)
}

/// The exact set `{namespaces, classes}` (no enumerations) as [`sorted_assoc`] gives it, for an
/// `assert_eq!` on an operator row's `Known` set: a containment check passes a set with an
/// entity too many or too few (WP-218 re-check e MF-1).
fn exact_assoc(
    namespaces: &[DeclId],
    classes: &[DeclId],
) -> (Vec<DeclId>, Vec<DeclId>, Vec<DeclId>) {
    sorted_assoc(&AssocSet {
        namespaces: namespaces.to_vec(),
        classes: classes.to_vec(),
        enums: vec![],
    })
}

/// The `Known` set of an operator row, as [`sorted_assoc`] gives it (panics on `Unknown`).
fn known_assoc(op: &OperatorExpr) -> (Vec<DeclId>, Vec<DeclId>, Vec<DeclId>) {
    sorted_assoc(op.assoc.as_known().unwrap_or_else(|| panic!("expected a Known set: {op:?}")))
}

// ===========================================================================
// §18.13 forms (11 named tests)
// ===========================================================================

#[test]
fn op_binary_member() {
    let src = r"
namespace n {
struct S {
    int v;
    S operator+(S rhs) const { return {v + rhs.v}; }
};
}
int f(n::S a, n::S b) {
    return (a + b).v;
}
";
    with_unit("op_binary_member", src, |u| {
        // Existing `written_refs` still leaves out `Role::Operator`.
        assert!(!written_refs(u).iter().any(|r| r.role == Role::Operator));

        let rows = op_refs_with_text(u, src, "+");
        assert_eq!(rows.len(), 1, "expected 1 Role::Operator row for `+`");
        let r = &rows[0];
        assert_eq!(r.how, Lookup::Member);
        assert_eq!(r.found_in, FoundScope::Local(LocalScope::ClassOrBase));
        assert_eq!(r.udir_path, DirectivePath::Absent);
        assert!(r.using_shadow.is_none());
        assert!(!r.rewritten);
        assert!(!r.reversed);
        assert_eq!(u.ast().decls.get(r.referent).kind(), DeclKind::CXXMethod);

        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        let op = &walked[0];
        assert_eq!(op.kind, OperatorKind::Binary);
        assert_eq!(span_text(u, src, op.expr_range), "a + b");
        assert_eq!(
            op.callee,
            OperatorCallee::Function {
                decl: r.referent,
                how: Lookup::Member,
                udir_path: DirectivePath::Absent,
                found_in: FoundScope::Local(LocalScope::ClassOrBase),
                using_shadow: None,
                rewritten: false,
                reversed: false,
            }
        );
        // WP-191 fix round 2 MF-A: non-member ADL ran for a member
        // `operator+` too ([over.match.oper]/3.2). Its row carried no ADL set
        // until the pin `76435783a` (`Unknown(NoKilnSet)`, Kiln K3); Kiln
        // WP-3791 records it, and the walk's set agrees (WP-218).
        let s_rec = find_decl(u, DeclKind::CXXRecord, "S");
        assert_eq!(known_assoc(op), exact_assoc(&[find_ns(u, "n")], &[s_rec]), "{op:?}");
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_binary_adl() {
    let src = r"
namespace n {
struct S { int v; };
S operator+(S a, S b) { return {a.v + b.v}; }
}
int f(n::S a, n::S b) {
    return (a + b).v;
}
";
    with_unit("op_binary_adl", src, |u| {
        let ns_n = find_ns(u, "n");
        let rec_s = find_decl(u, DeclKind::CXXRecord, "S");

        let rows = op_refs_with_text(u, src, "+");
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.how, Lookup::Adl);
        assert_eq!(r.found_in, FoundScope::Namespace(ns_n));
        assert_eq!(u.ast().decls.get(r.referent).kind(), DeclKind::Function);

        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        let op = &walked[0];
        assert_eq!(op.kind, OperatorKind::Binary);
        assert_eq!(span_text(u, src, op.expr_range), "a + b");
        assert_eq!(
            op.callee,
            OperatorCallee::Function {
                decl: r.referent,
                how: Lookup::Adl,
                udir_path: DirectivePath::Absent,
                found_in: FoundScope::Namespace(ns_n),
                using_shadow: None,
                rewritten: false,
                reversed: false,
            }
        );
        let assoc = op.assoc.as_known().expect("known assoc set");
        assert!(assoc.namespaces.contains(&ns_n));
        assert!(assoc.classes.contains(&rec_s));
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_unary() {
    let src = r"
namespace n {
struct S {
    int v;
    S operator-() const { return {-v}; }
    S operator++(int) { return {v++}; }
};
S operator~(S s) { return {~s.v}; }
}
int f(n::S s) {
    n::S a = -s;
    n::S b = s++;
    n::S c = ~s;
    return a.v + b.v + c.v;
}
";
    with_unit("op_unary", src, |u| {
        let ns_n = find_ns(u, "n");
        let s_rec = find_decl(u, DeclKind::CXXRecord, "S");
        let neg = op_refs_with_text(u, src, "-");
        assert_eq!(neg.len(), 1);
        assert_eq!(neg[0].how, Lookup::Member);
        assert_eq!(neg[0].found_in, FoundScope::Local(LocalScope::ClassOrBase));

        let inc = op_refs_with_text(u, src, "++");
        assert_eq!(inc.len(), 1);
        assert_eq!(inc[0].how, Lookup::Member);

        let tilde = op_refs_with_text(u, src, "~");
        assert_eq!(tilde.len(), 1);
        assert_eq!(tilde[0].how, Lookup::Adl);
        assert_eq!(tilde[0].found_in, FoundScope::Namespace(ns_n));

        let walked = operator_exprs(u);
        assert_eq!(walked.len(), 3);
        for op in &walked {
            assert_eq!(op.kind, OperatorKind::Unary);
            // WP-191 fix round 2 MF-A: member rows (`-`, `++`) carried no
            // ADL set until the pin `76435783a` (Kiln K3); from Kiln WP-3791
            // they carry the non-member set, as the non-member `~` does
            // (WP-218).
            // Exactly `{n::S}` in `n` (the postfix `++`'s `int` adds nothing).
            assert_eq!(known_assoc(op), exact_assoc(&[ns_n], &[s_rec]), "{op:?}");
        }
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_call() {
    let src = r"
namespace n {
struct Fn {
    int operator()(int x, int y) const { return x + y; }
};
}
int f(n::Fn g) {
    return g(1, 2);
}
";
    with_unit("op_call", src, |u| {
        let ns_n = find_ns(u, "n");
        let rows = op_refs_with_text(u, src, "(");
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.how, Lookup::Member);
        assert_eq!(r.found_in, FoundScope::Local(LocalScope::ClassOrBase));
        // §18.13: closing `)` recorded in lead.
        let close = r.close.expect("call operator records closing `)`");
        assert_eq!(&src[off(u, close)..=off(u, close)], ")");

        let walked = walked_with_text(u, src, "(");
        assert_eq!(walked.len(), 1);
        assert_eq!(walked[0].kind, OperatorKind::Call);
        assert_eq!(span_text(u, src, walked[0].expr_range), "g(1, 2)");
        assert!(walked[0].assoc.as_known().is_some_and(|a| a.namespaces.contains(&ns_n)));
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_subscript() {
    let src = r"
namespace n {
struct Vec {
    int operator[](int i) const { return i; }
};
}
int f(n::Vec v) {
    return v[3];
}
";
    with_unit("op_subscript", src, |u| {
        let ns_n = find_ns(u, "n");
        let rows = op_refs_with_text(u, src, "[");
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.how, Lookup::Member);
        assert_eq!(r.found_in, FoundScope::Local(LocalScope::ClassOrBase));
        // §18.13: closing `]` recorded in lead.
        let close = r.close.expect("subscript operator records closing `]`");
        assert_eq!(&src[off(u, close)..=off(u, close)], "]");

        let walked = walked_with_text(u, src, "[");
        assert_eq!(walked.len(), 1);
        assert_eq!(walked[0].kind, OperatorKind::Subscript);
        assert_eq!(span_text(u, src, walked[0].expr_range), "v[3]");
        assert!(walked[0].assoc.as_known().is_some_and(|a| a.namespaces.contains(&ns_n)));
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_arrow() {
    let src = r"
namespace n {
struct Inner { int x; };
struct Ptr {
    Inner* p;
    Inner* operator->() const { return p; }
};
}
int f(n::Ptr ptr) {
    return ptr->x;
}
";
    with_unit("op_arrow", src, |u| {
        let ns_n = find_ns(u, "n");
        let rows = op_refs_with_text(u, src, "->");
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.how, Lookup::Member);
        assert_eq!(r.found_in, FoundScope::Local(LocalScope::ClassOrBase));

        let walked = walked_with_text(u, src, "->");
        assert_eq!(walked.len(), 1);
        assert_eq!(walked[0].kind, OperatorKind::Arrow);
        assert!(walked[0].assoc.as_known().is_some_and(|a| a.namespaces.contains(&ns_n)));
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_rewritten_comparison() {
    let src = r"
namespace n {
struct Eq {
    int v;
    bool operator==(Eq rhs) const { return v == rhs.v; }
};
struct Ord {
    int v;
    int operator<=>(Ord rhs) const { return v - rhs.v; }
};
}
bool f(n::Eq a, n::Eq b, n::Ord c, n::Ord d) {
    return (a != b) && (c < d);
}
";
    with_unit("op_rewritten_comparison", src, |u| {
        let neq = op_refs_with_text(u, src, "!=");
        assert_eq!(neq.len(), 1);
        assert!(neq[0].rewritten, "`a != b` rewritten from `operator==`");
        assert!(!neq[0].reversed);
        assert_eq!(neq[0].how, Lookup::Member);

        let lt = op_refs_with_text(u, src, "<");
        assert_eq!(lt.len(), 1);
        assert!(lt[0].rewritten, "`c < d` rewritten from `operator<=>`");
        assert!(!lt[0].reversed);
        assert_eq!(lt[0].how, Lookup::Member);

        let w_neq = walked_with_text(u, src, "!=");
        assert_eq!(w_neq.len(), 1);
        assert_eq!(w_neq[0].kind, OperatorKind::RewrittenComparison);
        assert_eq!(span_text(u, src, w_neq[0].expr_range), "a != b");
        assert!(matches!(
            w_neq[0].callee,
            OperatorCallee::Function { rewritten: true, reversed: false, .. }
        ));

        let w_lt = walked_with_text(u, src, "<");
        assert_eq!(w_lt.len(), 1);
        assert_eq!(w_lt[0].kind, OperatorKind::RewrittenComparison);
        assert_eq!(span_text(u, src, w_lt[0].expr_range), "c < d");
        assert!(matches!(
            w_lt[0].callee,
            OperatorCallee::Function { rewritten: true, reversed: false, .. }
        ));

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_reversed() {
    let src = r"
namespace n {
struct S {
    int v;
    bool operator==(int x) const { return v == x; }
    int operator<=>(int x) const { return v - x; }
};
}
bool f(n::S s) {
    return (1 == s) && (2 < s);
}
";
    with_unit("op_reversed", src, |u| {
        let eq = op_refs_with_text(u, src, "==");
        assert_eq!(eq.len(), 1);
        assert!(eq[0].rewritten);
        assert!(eq[0].reversed, "`1 == s` must have REF_REVERSED");
        assert_eq!(eq[0].how, Lookup::Member);

        let lt = op_refs_with_text(u, src, "<");
        assert_eq!(lt.len(), 1);
        assert!(lt[0].rewritten);
        assert!(lt[0].reversed, "`2 < s` must have REF_REVERSED");
        assert_eq!(lt[0].how, Lookup::Member);

        let w_eq = walked_with_text(u, src, "==");
        assert_eq!(w_eq.len(), 1);
        assert_eq!(w_eq[0].kind, OperatorKind::RewrittenComparison);
        assert_eq!(span_text(u, src, w_eq[0].expr_range), "1 == s");
        assert!(matches!(
            w_eq[0].callee,
            OperatorCallee::Function { rewritten: true, reversed: true, .. }
        ));

        let w_lt = walked_with_text(u, src, "<");
        assert_eq!(w_lt.len(), 1);
        assert_eq!(w_lt[0].kind, OperatorKind::RewrittenComparison);
        assert_eq!(span_text(u, src, w_lt[0].expr_range), "2 < s");
        assert!(matches!(
            w_lt[0].callee,
            OperatorCallee::Function { rewritten: true, reversed: true, .. }
        ));

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn udl_suffix() {
    let src = r#"
namespace lit {
unsigned long long operator""_km(unsigned long long v) { return v * 1000; }
}
using namespace lit;
unsigned long long f() {
    return 42_km;
}
"#;
    with_unit("udl_suffix", src, |u| {
        let ns_lit = find_ns(u, "lit");
        // Existing `written_refs` still leaves out `Role::UdSuffix`.
        assert!(!written_refs(u).iter().any(|r| r.role == Role::UdSuffix));

        let udls: Vec<DetailedRef> =
            all_written_refs(u).into_iter().filter(|r| r.role == Role::UdSuffix).collect();
        assert_eq!(udls.len(), 1);
        let r = &udls[0];
        assert_eq!(span_text(u, src, r.name), "_km");
        assert_eq!(r.how, Lookup::Unqualified);
        assert_eq!(r.found_in, FoundScope::Namespace(ns_lit));
        assert_eq!(r.udir_path.directives(u.ast()).len(), 1, "found through `using namespace lit`");
        assert_eq!(u.ast().decls.get(r.referent).kind(), DeclKind::Function);
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_new() {
    let src = r"
using size_t = decltype(sizeof(0));
namespace n {
struct Box {
    int x;
    static void* operator new(size_t sz);
    static void operator delete(void* p);
};
}
void f() {
    n::Box* b = new n::Box{1};
    delete b;
}
";
    with_unit("op_new", src, |u| {
        // Kiln §18.13.6: `new` and `delete` lookup in a named scope has
        // `how == Lookup::Qualified`.
        let new_rows = op_refs_with_text(u, src, "new");
        assert_eq!(new_rows.len(), 1);
        assert_eq!(new_rows[0].how, Lookup::Qualified);
        assert_eq!(new_rows[0].found_in, FoundScope::Local(LocalScope::ClassOrBase));

        let del_rows = op_refs_with_text(u, src, "delete");
        assert_eq!(del_rows.len(), 1);
        assert_eq!(del_rows[0].how, Lookup::Qualified);
        assert_eq!(del_rows[0].found_in, FoundScope::Local(LocalScope::ClassOrBase));

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn op_co_await() {
    let src = r"
namespace std {
template <class R, class...> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
    static coroutine_handle from_address(void*) noexcept { return {}; }
    void* address() const noexcept { return nullptr; }
    operator coroutine_handle<void>() const noexcept { return {}; }
};
struct suspend_never {
    bool await_ready() const noexcept { return true; }
    void await_suspend(coroutine_handle<>) const noexcept {}
    void await_resume() const noexcept {}
};
}
namespace cor {
struct Awaiter {
    bool await_ready() const noexcept { return true; }
    void await_suspend(std::coroutine_handle<>) const noexcept {}
    int await_resume() const noexcept { return 7; }
};
struct Awaitable {};
Awaiter operator co_await(Awaitable) { return {}; }
struct Task {
    struct promise_type {
        Task get_return_object() { return {}; }
        std::suspend_never initial_suspend() { return {}; }
        std::suspend_never final_suspend() noexcept { return {}; }
        void return_void() {}
        void unhandled_exception() {}
    };
};
}
cor::Task f(cor::Awaitable a, cor::Awaiter direct) {
    (void) co_await a;
    (void) co_await direct;
}
";
    with_unit("op_co_await", src, |u| {
        let ns_cor = find_ns(u, "cor");
        let rows = op_refs_with_text(u, src, "co_await");
        assert_eq!(rows.len(), 1, "only `co_await a` invokes `operator co_await`");
        assert_eq!(rows[0].how, Lookup::Adl);
        assert_eq!(rows[0].found_in, FoundScope::Namespace(ns_cor));

        let walked = walked_with_text(u, src, "co_await");
        assert_eq!(
            walked.len(),
            2,
            "both `co_await a` (overloaded) and `co_await direct` (built-in) walked"
        );
        assert_eq!(walked[0].kind, OperatorKind::Coawait);
        assert!(matches!(
            walked[0].callee,
            OperatorCallee::Function { decl, how: Lookup::Adl, .. } if decl == rows[0].referent
        ));
        let awaitable = find_decl(u, DeclKind::CXXRecord, "Awaitable");
        assert_eq!(known_assoc(&walked[0]), exact_assoc(&[ns_cor], &[awaitable]));

        assert_eq!(walked[1].kind, OperatorKind::Coawait);
        assert_eq!(walked[1].callee, OperatorCallee::Builtin);
        // WP-191 fix round 2 MF-A: non-member lookup ran ADL on the
        // awaitable of a `co_await` with no `operator co_await`. Kiln
        // recorded no entry for it until the pin `76435783a`
        // (`Unknown(NoKilnSet)`, K2); Kiln WP-3790 records a `REF_BUILTIN`
        // row with the set, and the walk agrees (WP-218).
        let awaiter = find_decl(u, DeclKind::CXXRecord, "Awaiter");
        assert_eq!(known_assoc(&walked[1]), exact_assoc(&[ns_cor], &[awaiter]));

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

// ===========================================================================
// Built-in selections walked (2 named tests)
// ===========================================================================

#[test]
fn builtin_selection_enum_operands_walked() {
    let src = r"
namespace ns {
enum E { A = 1, B = 2 };
enum class Scoped { X = 1, Y = 2 };
}
int f(ns::E e1, ns::E e2, ns::Scoped s1, ns::Scoped s2, int* arr) {
    int a = e1 + e2;
    int b = ~e1;
    bool c = s1 == s2;
    int d = arr[e1];
    return a + b + (c ? 1 : 0) + d;
}
";
    with_unit("builtin_selection_enum_operands_walked", src, |u| {
        let ns = find_ns(u, "ns");
        let enum_e = find_decl(u, DeclKind::Enum, "E");
        let enum_s = find_decl(u, DeclKind::Enum, "Scoped");

        // Kiln records NO `Role::Operator` row for any built-in operator.
        assert!(!all_written_refs(u).iter().any(|r| r.role == Role::Operator));

        let walked = operator_exprs(u);
        assert_eq!(
            walked.len(),
            4,
            "expected 4 built-in operator expressions on enum operands (`+`, `~`, `==`, `[]`), got: {walked:#?}"
        );

        let plus = walked.iter().find(|o| span_text(u, src, o.op_range) == "+").unwrap();
        assert_eq!(plus.kind, OperatorKind::Binary);
        assert_eq!(plus.callee, OperatorCallee::Builtin);
        let a_plus = plus.assoc.as_known().unwrap();
        assert!(a_plus.namespaces.contains(&ns));
        assert!(a_plus.enums.contains(&enum_e));

        let tilde = walked.iter().find(|o| span_text(u, src, o.op_range) == "~").unwrap();
        assert_eq!(tilde.kind, OperatorKind::Unary);
        assert_eq!(tilde.callee, OperatorCallee::Builtin);
        assert!(tilde.assoc.as_known().unwrap().enums.contains(&enum_e));

        let eq = walked.iter().find(|o| span_text(u, src, o.op_range) == "==").unwrap();
        assert_eq!(eq.kind, OperatorKind::Binary);
        assert_eq!(eq.callee, OperatorCallee::Builtin);
        assert!(eq.assoc.as_known().unwrap().enums.contains(&enum_s));
        assert!(eq.assoc.as_known().unwrap().namespaces.contains(&ns));

        let sub = walked.iter().find(|o| span_text(u, src, o.op_range) == "[").unwrap();
        assert_eq!(sub.kind, OperatorKind::Subscript);
        assert_eq!(sub.callee, OperatorCallee::Builtin);
        assert!(sub.assoc.as_known().unwrap().enums.contains(&enum_e));

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

#[test]
fn builtin_selection_class_with_conversion() {
    let src = r"
namespace ns {
struct Num {
    int v;
    operator int() const { return v; }
};
struct Ptr {
    int* p;
    operator int*() const { return p; }
};
}
int f(ns::Num c, ns::Ptr p) {
    int a = c + 1;
    int b = -c;
    int d = p[0];
    int e = (int)c + 1;
    int g = c.operator int() + 1;
    return a + b + d + e + g;
}
";
    with_unit("builtin_selection_class_with_conversion", src, |u| {
        let ns = find_ns(u, "ns");
        let rec_num = find_decl(u, DeclKind::CXXRecord, "Num");
        let rec_ptr = find_decl(u, DeclKind::CXXRecord, "Ptr");

        assert!(!all_written_refs(u).iter().any(|r| r.role == Role::Operator));

        let walked = operator_exprs(u);
        // Only `c + 1`, `-c`, and `p[0]` have class-typed operands;
        // `(int)c + 1` and `c.operator int() + 1` have `int` operands and must
        // NOT be yielded.
        assert_eq!(
            walked.len(),
            3,
            "expected 3 built-in operator expressions on converting classes, got: {walked:#?}"
        );

        let plus = walked.iter().find(|o| span_text(u, src, o.op_range) == "+").unwrap();
        assert_eq!(span_text(u, src, plus.expr_range), "c + 1");
        assert_eq!(plus.callee, OperatorCallee::Builtin);
        let a_plus = plus.assoc.as_known().unwrap();
        assert!(a_plus.namespaces.contains(&ns));
        assert!(a_plus.classes.contains(&rec_num));

        let neg = walked.iter().find(|o| span_text(u, src, o.op_range) == "-").unwrap();
        assert_eq!(neg.callee, OperatorCallee::Builtin);
        assert!(neg.assoc.as_known().unwrap().classes.contains(&rec_num));

        let sub = walked.iter().find(|o| span_text(u, src, o.op_range) == "[").unwrap();
        assert_eq!(sub.kind, OperatorKind::Subscript);
        assert_eq!(sub.callee, OperatorCallee::Builtin);
        assert!(sub.assoc.as_known().unwrap().classes.contains(&rec_ptr));

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

// ===========================================================================
// Associated sets from canonical operand types (5 named tests)
// ===========================================================================

#[test]
fn assoc_set_template_argument() {
    let src = r"
namespace tmpl_ns {
template <class T> struct Box { T x; };
}
namespace arg_ns {
struct Item {};
}
namespace ttp_ns {
template <class> struct Tag {};
}
namespace hold_ns {
template <template <class> class TT> struct Holder {};
}
tmpl_ns::Box<arg_ns::Item> box_v;
hold_ns::Holder<ttp_ns::Tag> hold_v;
";
    with_unit("assoc_set_template_argument", src, |u| {
        let tmpl_ns = find_ns(u, "tmpl_ns");
        let arg_ns = find_ns(u, "arg_ns");
        let item = find_decl(u, DeclKind::CXXRecord, "Item");

        let set = associated_set(u, &[var_type(u, "box_v")]).as_known().unwrap().clone();
        assert!(set.namespaces.contains(&tmpl_ns), "template's own namespace");
        assert!(set.namespaces.contains(&arg_ns), "template argument's namespace");
        assert!(set.classes.contains(&item), "template argument's class");

        let hold_ns = find_ns(u, "hold_ns");
        let ttp_ns = find_ns(u, "ttp_ns");
        let set2 = associated_set(u, &[var_type(u, "hold_v")]).as_known().unwrap().clone();
        assert!(set2.namespaces.contains(&hold_ns));
        assert!(set2.namespaces.contains(&ttp_ns), "template-template argument's namespace");
    });
}

#[test]
fn assoc_set_base_and_enclosing() {
    let src = r"
namespace base_ns {
struct GrandBase {};
struct Base : GrandBase {};
}
namespace outer_ns {
struct Outer {
    struct Inner : base_ns::Base {};
};
}
outer_ns::Outer::Inner v;
";
    with_unit("assoc_set_base_and_enclosing", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let outer_ns = find_ns(u, "outer_ns");
        let grand = find_decl(u, DeclKind::CXXRecord, "GrandBase");
        let base = find_decl(u, DeclKind::CXXRecord, "Base");
        let outer = find_decl(u, DeclKind::CXXRecord, "Outer");
        let inner = find_decl(u, DeclKind::CXXRecord, "Inner");

        let set = associated_set(u, &[var_type(u, "v")]).as_known().unwrap().clone();
        assert!(set.classes.contains(&inner));
        assert!(set.classes.contains(&outer), "enclosing class");
        assert!(set.classes.contains(&base), "direct base");
        assert!(set.classes.contains(&grand), "indirect base");
        assert!(set.namespaces.contains(&outer_ns));
        assert!(set.namespaces.contains(&base_ns));
    });
}

#[test]
fn assoc_set_pointer_array() {
    let src = r"
namespace ptr_ns { struct P {}; }
namespace arr_ns { struct A {}; }
namespace ret_ns { struct R {}; }
namespace par_ns { struct Q {}; }
namespace mem_ns { struct M {}; }
namespace fld_ns { struct F {}; }

ptr_ns::P* p_v;
arr_ns::A a_v[4];
ret_ns::R (*fn_v)(par_ns::Q&);
fld_ns::F mem_ns::M::* mp_v;
";
    with_unit("assoc_set_pointer_array", src, |u| {
        let s_p = associated_set(u, &[var_type(u, "p_v")]).as_known().unwrap().clone();
        assert!(s_p.namespaces.contains(&find_ns(u, "ptr_ns")));
        assert!(s_p.classes.contains(&find_decl(u, DeclKind::CXXRecord, "P")));

        let s_a = associated_set(u, &[var_type(u, "a_v")]).as_known().unwrap().clone();
        assert!(s_a.namespaces.contains(&find_ns(u, "arr_ns")));
        assert!(s_a.classes.contains(&find_decl(u, DeclKind::CXXRecord, "A")));

        let s_fn = associated_set(u, &[var_type(u, "fn_v")]).as_known().unwrap().clone();
        assert!(s_fn.namespaces.contains(&find_ns(u, "ret_ns")));
        assert!(s_fn.namespaces.contains(&find_ns(u, "par_ns")));
        assert!(s_fn.classes.contains(&find_decl(u, DeclKind::CXXRecord, "R")));
        assert!(s_fn.classes.contains(&find_decl(u, DeclKind::CXXRecord, "Q")));

        let s_memptr = associated_set(u, &[var_type(u, "mp_v")]).as_known().unwrap().clone();
        assert!(s_memptr.namespaces.contains(&find_ns(u, "mem_ns")));
        assert!(s_memptr.namespaces.contains(&find_ns(u, "fld_ns")));
        assert!(s_memptr.classes.contains(&find_decl(u, DeclKind::CXXRecord, "M")));
        assert!(s_memptr.classes.contains(&find_decl(u, DeclKind::CXXRecord, "F")));
    });
}

#[test]
fn assoc_set_dependency_template() {
    // Nested specialisation: Outer<Inner<Leaf>> in three distinct namespaces,
    // plus an inline namespace to verify inline closure. `Wrap` holds `T x;`
    // so `Mid<Leaf>` is instantiated in this translation unit.
    let src = r"
namespace lib {
inline namespace v1 {
template <class T> struct Wrap { T x; };
}
}
namespace mid {
template <class T> struct Mid { T x; };
}
namespace leaf {
struct Leaf {};
}
lib::Wrap<mid::Mid<leaf::Leaf>> w;
";
    with_unit("assoc_set_dependency_template", src, |u| {
        let ns_lib = find_ns(u, "lib");
        let ns_v1 = find_ns(u, "v1");
        let ns_mid = find_ns(u, "mid");
        let ns_leaf = find_ns(u, "leaf");
        let leaf_c = find_decl(u, DeclKind::CXXRecord, "Leaf");

        let set = associated_set(u, &[var_type(u, "w")]).as_known().unwrap().clone();
        assert!(set.namespaces.contains(&ns_v1), "inline namespace of template");
        assert!(set.namespaces.contains(&ns_lib), "enclosing namespace of inline namespace");
        assert!(set.namespaces.contains(&ns_mid), "middle template namespace");
        assert!(set.namespaces.contains(&ns_leaf), "deepest template argument namespace");
        assert!(set.classes.contains(&leaf_c));
    });
}

#[test]
fn assoc_set_unknown_type_reported() {
    let src = r"
namespace n { struct S {}; }
template <class T>
auto dep_add(T a, n::S b) {
    return a + b;
}
";
    with_unit("assoc_set_unknown_type_reported", src, |u| {
        // Direct fail-closed checks on dependent, error, and template-parameter types.
        assert_eq!(
            associated_set(u, &[QualType::DEPENDENT]),
            AssocSetResult::Unknown(AssocUnknown::DependentOrError)
        );
        assert_eq!(
            associated_set(u, &[QualType::ERROR]),
            AssocSetResult::Unknown(AssocUnknown::DependentOrError)
        );
        let t_param = find_decl(u, DeclKind::TemplateTypeParm, "T");
        let t_ty = u.ast().decls.get(t_param).ty().unwrap();
        let t_res = associated_set(u, &[t_ty]);
        assert_eq!(t_res, AssocSetResult::Unknown(AssocUnknown::DependentOrError));
        assert_eq!(t_res.cause_str(), Some("assoc/dependent-or-error"));
        // Mixing a known type with a dependent type still fails closed!
        let rec_s = find_decl(u, DeclKind::CXXRecord, "S");
        let s_ty = u.ast().decls.get(rec_s).ty().unwrap();
        assert_eq!(
            associated_set_of_types(u.ast(), &[s_ty, QualType::DEPENDENT]),
            AssocSetResult::Unknown(AssocUnknown::DependentOrError)
        );

        // Template pattern's `a + b` has a dependent operand: must be walked
        // with `OperatorCallee::Dependent` and `AssocSetResult::Unknown`
        // (NEVER `Known(empty)`).
        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        assert_eq!(walked[0].callee, OperatorCallee::Dependent);
        assert_eq!(walked[0].assoc, AssocSetResult::Unknown(AssocUnknown::DependentOrError));

        // Also check `all_dependent_names` exposes dependent operators when
        // Kiln records one, while `all_instances` works without panicking.
        let _ = all_dependent_names(u);
        let _ = all_instances(u);
    });
}

// ===========================================================================
// Found-in scopes (5 named tests)
// ===========================================================================

#[test]
fn found_in_block() {
    let src = r"
namespace n { int g = 1; }
int f(int param) {
    int local_x = 10;
    extern int ext_v;
    return local_x + param + ext_v;
}
";
    with_unit("found_in_block", src, |u| {
        let refs = all_written_refs(u);

        let local_ref = refs.iter().find(|r| span_text(u, src, r.name) == "local_x").unwrap();
        assert_eq!(local_ref.found_in, FoundScope::Local(LocalScope::Block));
        assert!(local_ref.found_in.is_local());
        assert!(local_ref.found_in.namespace().is_none());

        let param_ref = refs.iter().find(|r| span_text(u, src, r.name) == "param").unwrap();
        assert_eq!(param_ref.found_in, FoundScope::Local(LocalScope::FunctionParams));
        assert!(param_ref.found_in.is_local());

        let ext_ref = refs.iter().find(|r| span_text(u, src, r.name) == "ext_v").unwrap();
        assert_eq!(ext_ref.found_in, FoundScope::Local(LocalScope::Block));
    });
}

#[test]
fn found_in_class_base() {
    let src = r"
namespace ns {
struct Base {
    int base_field;
    int base_method() const { return base_field; }
};
struct Derived : Base {
    Derived* self_ptr() { return this; }
    int read() const {
        return base_field + base_method();
    }
};
}
int f(ns::Derived d) {
    return d.base_field + d.base_method();
}
";
    with_unit("found_in_class_base", src, |u| {
        let refs = all_written_refs(u);

        // Unqualified lookup inside `Derived::read` finding `Base::base_field`
        // and `Base::base_method`, plus member access `d.base_field` and
        // `d.base_method`: EVERY single one must be `ClassOrBase`, NEVER
        // `Namespace(ns)`.
        let base_field_refs: Vec<&DetailedRef> =
            refs.iter().filter(|r| span_text(u, src, r.name) == "base_field").collect();
        assert_eq!(base_field_refs.len(), 3);
        for r in base_field_refs {
            assert_eq!(r.found_in, FoundScope::Local(LocalScope::ClassOrBase));
            assert!(r.found_in.namespace().is_none());
        }

        let base_method_refs: Vec<&DetailedRef> =
            refs.iter().filter(|r| span_text(u, src, r.name) == "base_method").collect();
        assert_eq!(base_method_refs.len(), 2);
        for r in base_method_refs {
            assert_eq!(r.found_in, FoundScope::Local(LocalScope::ClassOrBase));
        }

        // Injected-class-name `Derived` inside `Derived::self_ptr`.
        let injected = refs
            .iter()
            .find(|r| r.how == Lookup::Injected && span_text(u, src, r.name) == "Derived")
            .expect("injected-class-name ref for `Derived`");
        assert_eq!(injected.found_in, FoundScope::Local(LocalScope::ClassOrBase));
    });
}

#[test]
fn found_in_template_parameter() {
    let src = r"
template <class TParam, int NParam>
struct Holder {
    TParam arr[NParam];
};
";
    with_unit("found_in_template_parameter", src, |u| {
        let refs = all_written_refs(u);

        let tp = refs.iter().find(|r| span_text(u, src, r.name) == "TParam").unwrap();
        assert_eq!(tp.found_in, FoundScope::Local(LocalScope::TemplateParams));

        let np = refs.iter().find(|r| span_text(u, src, r.name) == "NParam").unwrap();
        assert_eq!(np.found_in, FoundScope::Local(LocalScope::TemplateParams));
    });
}

#[test]
fn found_in_lambda() {
    let src = r"
int f() {
    auto lam = [cap = 1](int lp) {
        int lvar = 2;
        return cap + lp + lvar;
    };
    return lam(3);
}
";
    with_unit("found_in_lambda", src, |u| {
        let refs = all_written_refs(u);

        let lp = refs.iter().find(|r| span_text(u, src, r.name) == "lp").unwrap();
        assert_eq!(lp.found_in, FoundScope::Local(LocalScope::Lambda));

        let lvar = refs.iter().find(|r| span_text(u, src, r.name) == "lvar").unwrap();
        assert_eq!(lvar.found_in, FoundScope::Local(LocalScope::Lambda));

        let cap = refs.iter().find(|r| span_text(u, src, r.name) == "cap").unwrap();
        assert_eq!(cap.found_in, FoundScope::Local(LocalScope::Lambda));
    });
}

#[test]
fn found_in_namespace() {
    let src = r"
int global_var = 1;
namespace alpha {
int ns_var = 2;
enum Unscoped { U1 = 1, U2 = U1 + 1 };
enum class Scoped { S1 = 1 };
}
int f() {
    int a = global_var;
    int b = alpha::ns_var;
    int c = alpha::U1;
    int d = alpha::Unscoped::U1;
    auto e = alpha::Scoped::S1;
    return a + b + c + d + (int)e;
}
";
    with_unit("found_in_namespace", src, |u| {
        let tu = u.ast().tu;
        let ns_alpha = find_ns(u, "alpha");
        let refs = all_written_refs(u);

        let g = refs.iter().find(|r| span_text(u, src, r.name) == "global_var").unwrap();
        assert_eq!(g.found_in, FoundScope::Namespace(tu));
        assert!(!g.found_in.is_local());
        assert_eq!(g.found_in.namespace(), Some(tu));

        let nv = refs.iter().find(|r| span_text(u, src, r.name) == "ns_var").unwrap();
        assert_eq!(nv.found_in, FoundScope::Namespace(ns_alpha));

        // `U1` referenced inside `enum Unscoped { ..., U2 = U1 + 1 }` is in
        // enumeration scope; `alpha::U1` is found in `namespace alpha`;
        // `alpha::Unscoped::U1` and `alpha::Scoped::S1` are in `Enumeration`.
        let u1_refs: Vec<&DetailedRef> =
            refs.iter().filter(|r| span_text(u, src, r.name) == "U1").collect();
        assert_eq!(u1_refs.len(), 3);
        assert_eq!(u1_refs[0].found_in, FoundScope::Local(LocalScope::Enumeration));
        assert_eq!(u1_refs[1].found_in, FoundScope::Namespace(ns_alpha));
        assert_eq!(u1_refs[2].found_in, FoundScope::Local(LocalScope::Enumeration));

        let s1 = refs.iter().find(|r| span_text(u, src, r.name) == "S1").unwrap();
        assert_eq!(s1.found_in, FoundScope::Local(LocalScope::Enumeration));
    });
}

// ===========================================================================
// Using-declarations and using-directives (2 named tests)
// ===========================================================================

#[test]
fn found_through_using_declaration() {
    let src = r"
namespace src_ns {
int target = 42;
}
namespace dst_ns {
using src_ns::target;
}
int f() {
    int a = dst_ns::target;
    using src_ns::target;
    int b = target;
    return a + b;
}
";
    with_unit("found_through_using_declaration", src, |u| {
        let ast = u.ast();
        let ns_dst = find_ns(u, "dst_ns");
        let target_decl = find_decl(u, DeclKind::Var, "target");

        let refs = all_written_refs(u);
        let target_refs: Vec<&DetailedRef> = refs
            .iter()
            .filter(|r| r.role == Role::Expr && span_text(u, src, r.name) == "target")
            .collect();
        assert_eq!(target_refs.len(), 2);

        // 1. `dst_ns::target`: found via namespace-scope using-declaration in `dst_ns`.
        let r1 = target_refs[0];
        assert_eq!(r1.referent, target_decl);
        assert_eq!(r1.how, Lookup::Qualified);
        assert_eq!(r1.found_in, FoundScope::Namespace(ns_dst));
        assert!(r1.via_using());
        let sh1 = r1.using_shadow.expect("using shadow for `dst_ns::target`");
        assert_eq!(sh1.underlying, target_decl);
        let udecl1 = sh1.using_decl.expect("introducing Using decl");
        assert_eq!(ast.decls.get(udecl1).kind(), DeclKind::Using);
        assert!(ast.using_shadows(udecl1).any(|s| s == sh1.shadow));
        assert!(ast.using_named(udecl1).any(|n| n.shadow == sh1.shadow && n.target == target_decl));

        // 2. `target` in `f()`: found via block-scope using-declaration.
        let r2 = target_refs[1];
        assert_eq!(r2.referent, target_decl);
        assert_eq!(r2.how, Lookup::Unqualified);
        assert_eq!(r2.found_in, FoundScope::Local(LocalScope::Block));
        assert!(r2.via_using());
        let sh2 = r2.using_shadow.expect("using shadow for block `target`");
        assert_eq!(sh2.underlying, target_decl);
        let udecl2 = sh2.using_decl.expect("introducing block Using decl");
        assert_eq!(ast.decls.get(udecl2).kind(), DeclKind::Using);
        assert_ne!(sh1.shadow, sh2.shadow);
    });
}

#[test]
fn found_through_directive_qualified() {
    let src = r"
namespace a { int x = 7; }
namespace b { using namespace a; }
int y = b::x;
";
    with_unit("found_through_directive_qualified", src, |u| {
        let ast = u.ast();
        let ns_a = find_ns(u, "a");
        let var_x = find_decl(u, DeclKind::Var, "x");

        let refs = all_written_refs(u);
        let rx = refs
            .iter()
            .find(|r| r.role == Role::Expr && span_text(u, src, r.name) == "x")
            .expect("ref to `b::x`");
        assert_eq!(rx.referent, var_x);
        assert_eq!(rx.how, Lookup::Qualified);
        assert_eq!(rx.found_in, FoundScope::Namespace(ns_a));
        assert!(rx.using_shadow.is_none());
        let udir = *rx
            .udir_path
            .directives(ast)
            .last()
            .expect("`b::x` was found through `using namespace a`");
        assert_eq!(ast.decls.get(udir).kind(), DeclKind::UsingDirective);
        assert_eq!(ast.using_target(udir), Some(ns_a));
    });
}

// ===========================================================================
// Walk agreement with Kiln rows (named test) + all-roles audit
// ===========================================================================

#[test]
fn walk_agrees_with_kiln_row() {
    let src = r"
namespace ops {
struct N {
    int v;
    N operator+(N r) const { return {v + r.v}; }
    N operator-() const { return {-v}; }
    int operator[](int i) const { return v + i; }
    int operator()(int i) const { return v * i; }
    bool operator==(int x) const { return v == x; }
    int operator<=>(int x) const { return v - x; }
};
N operator*(N a, N b) { return {a.v * b.v}; }
N operator,(N a, N b) { return {a.v + b.v}; }
struct Target { int z; };
struct Ptr {
    Target* p;
    Target* operator->() const { return p; }
};
struct Iter {
    int* p;
    bool operator!=(Iter o) const { return p != o.p; }
    Iter& operator++() { ++p; return *this; }
    int operator*() const { return *p; }
};
struct Range {
    int data[2];
    Iter begin() { return {data}; }
    Iter end() { return {data + 2}; }
};
enum E { E1 = 1, E2 = 2 };
}

int test_all(ops::N a, ops::N b, ops::Ptr p, ops::Range r, ops::E e) {
    ops::N s = a + b;
    ops::N m = a * b;
    ops::N u = -a;
    int sub = a[1];
    int call = a(2);
    int arr = p->z;
    bool rw1 = a != 3;
    bool rw2 = 3 == a;
    bool rw3 = 4 < a;
    ops::N cm = (a, b);
    int bi = e + ops::E2;
    int sum = 0;
    for (int x : r) {
        sum += x;
    }
    return s.v + m.v + u.v + sub + call + arr + rw1 + rw2 + rw3 + cm.v + bi + sum;
}
";
    with_unit("walk_agrees_with_kiln_row", src, |u| {
        let mismatches = check_walk_agrees_with_kiln(u);
        assert!(mismatches.is_empty(), "walk/Kiln disagreements: {mismatches:#?}");

        let walked = operator_exprs(u);
        // 10 overloaded written operators (`+`, `*`, `-`, `[`, `(`, `->`, `!=`,
        // `==`, `<`, `,`) + 1 built-in enum `+`. Synthesized range-for
        // `!=`, `++`, `*` must NOT be yielded!
        assert_eq!(walked.len(), 11, "unexpected walked operators: {walked:#?}");

        // Verify ADL ref on ordinary call also exposes `adl` set on `DetailedRef`.
        let refs = all_written_refs(u);
        let op_rows: Vec<&DetailedRef> = refs.iter().filter(|r| r.role == Role::Operator).collect();
        assert_eq!(op_rows.len(), 10);
    });
}

#[test]
fn adl_and_both_expose_associated_set_on_detailed_ref() {
    let src = r"
namespace n {
struct S {};
void only_adl(S) {}
void both_fn(S) {}
}
using n::both_fn;
void f(n::S s) {
    only_adl(s);
    both_fn(s);
}
";
    with_unit("adl_and_both_expose_associated_set_on_detailed_ref", src, |u| {
        let ns_n = find_ns(u, "n");
        let rec_s = find_decl(u, DeclKind::CXXRecord, "S");
        let refs = all_written_refs(u);

        let r_adl = refs.iter().find(|r| span_text(u, src, r.name) == "only_adl").unwrap();
        assert_eq!(r_adl.how, Lookup::Adl);
        let set_adl = whole_adl(r_adl);
        assert!(set_adl.namespaces.contains(&ns_n));
        assert!(set_adl.classes.contains(&rec_s));

        let r_both = refs
            .iter()
            .find(|r| r.role == Role::Expr && span_text(u, src, r.name) == "both_fn")
            .unwrap();
        assert_eq!(r_both.how, Lookup::Both);
        let set_both = whole_adl(r_both);
        assert!(set_both.namespaces.contains(&ns_n));
        assert!(set_both.classes.contains(&rec_s));
    });
}

#[test]
fn found_in_all_roles_covered() {
    // Exercises all 18 RefRole variants (Expr, Type, Nns, Base, MemInit,
    // Template, Member, Concept, Elaborated, Redecl, SpecTarget, UsingDecl,
    // UsingDirective, NamespaceAlias, Designator, Operator, UdSuffix, Label) to
    // verify Kiln gives a referent/found-in scope for every role (WP-176 STOP,
    // updated for WP-191 RefRole::Label = 17).
    let src = r#"
namespace n {
template <class T> concept C = true;
struct Base { int bx; Base(int x) : bx(x) {} };
struct Derived : Base {
    int y;
    Derived(int x) : Base(x), y(x) {}
    Derived operator+(Derived o) const { return Derived(y + o.y); }
};
template <class T> struct Tpl { T v; };
template <> struct Tpl<int> { int v; };
void fwd();
unsigned long long operator""_u(unsigned long long v) { return v; }
}
namespace u_ns {
void only_using() {}
}
void n::fwd() {}
namespace alias_n = n;
using namespace alias_n;
using u_ns::only_using;
struct Agg {
    int a;
    friend struct n::Base;
};
template <n::C T> int use_c(T) { return 0; }
int run() {
    struct n::Base b(1);
    n::Derived d1(1), d2(2);
    n::Derived d3 = d1 + d2;
    n::Tpl<int> t{d3.y};
    Agg ag{ .a = t.v };
    only_using();
    goto done;
done:
    return ag.a + b.bx + use_c(1) + (int)5_u;
}
"#;
    with_unit("found_in_all_roles_covered", src, |u| {
        use std::collections::HashSet;
        let refs = all_written_refs(u);
        let seen_roles: HashSet<Role> = refs.iter().map(|r| r.role).collect();
        let all_roles = [
            Role::Expr,
            Role::Type,
            Role::Nns,
            Role::Base,
            Role::MemInit,
            Role::Template,
            Role::Member,
            Role::Concept,
            Role::Elaborated,
            Role::Redecl,
            Role::SpecTarget,
            Role::UsingDecl,
            Role::UsingDirective,
            Role::NamespaceAlias,
            Role::Designator,
            Role::Operator,
            Role::UdSuffix,
            Role::Label,
        ];
        for role in all_roles {
            assert!(
                seen_roles.contains(&role),
                "expected role {role:?} to be exercised in `found_in_all_roles_covered`"
            );
        }
        assert_all_roles_values(u, src, &refs);
        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

struct RoleExpect<'a> {
    role: Role,
    text: &'a str,
    found_in: FoundScope,
    how: Option<Lookup>,
    referent: Option<DeclId>,
}

impl<'a> RoleExpect<'a> {
    const fn new(
        role: Role,
        text: &'a str,
        found_in: FoundScope,
        how: Option<Lookup>,
        referent: Option<DeclId>,
    ) -> Self {
        Self { role, text, found_in, how, referent }
    }
}

fn assert_all_roles_values(u: &Unit<'_>, src: &str, refs: &[DetailedRef]) {
    let tu = u.ast().tu;
    let ns_n = find_ns(u, "n");
    let ns_u = find_ns(u, "u_ns");
    let ns_alias = find_decl(u, DeclKind::NamespaceAlias, "alias_n");
    let rec_base = find_decl(u, DeclKind::CXXRecord, "Base");
    let rec_derived = find_decl(u, DeclKind::CXXRecord, "Derived");
    let field_bx = find_decl(u, DeclKind::Field, "bx");
    let field_y = find_decl(u, DeclKind::Field, "y");
    let field_a = find_decl(u, DeclKind::Field, "a");
    let concept_c = find_decl(u, DeclKind::Concept, "C");
    let tpl = find_decl(u, DeclKind::ClassTemplate, "Tpl");
    let fwd_fn = find_decl(u, DeclKind::Function, "fwd");
    let only_using_fn = find_decl(u, DeclKind::Function, "only_using");
    let cls = FoundScope::Local(LocalScope::ClassOrBase);
    let find_role = |role: Role, text: &str| -> &DetailedRef {
        refs.iter()
            .find(|r| r.role == role && span_text(u, src, r.name) == text)
            .unwrap_or_else(|| panic!("expected ref with role {role:?} and text {text:?}"))
    };

    // 1. Role::Expr (block-local `d1` and via-using `only_using`)
    let r_d1 = find_role(Role::Expr, "d1");
    assert_eq!(r_d1.found_in, FoundScope::Local(LocalScope::Block));
    assert_eq!(r_d1.how, Lookup::Unqualified);
    let r_using_call = find_role(Role::Expr, "only_using");
    assert_eq!(r_using_call.found_in, FoundScope::Namespace(tu));
    assert_eq!(r_using_call.referent, only_using_fn);
    assert!(r_using_call.using_shadow.is_some());

    // 2. Role::Type (injected `Derived` -> ClassOrBase; qualified `n::Derived` -> ns_n)
    let r_type_inj = find_role(Role::Type, "Derived");
    assert_eq!(r_type_inj.found_in, cls);
    assert_eq!(r_type_inj.how, Lookup::Injected);
    assert_eq!(r_type_inj.referent, rec_derived);
    let r_type_qual = refs
        .iter()
        .find(|r| {
            r.role == Role::Type
                && span_text(u, src, r.name) == "Derived"
                && r.how == Lookup::Qualified
        })
        .expect("qualified Role::Type for `n::Derived`");
    assert_eq!(r_type_qual.found_in, FoundScope::Namespace(ns_n));
    assert_eq!(r_type_qual.referent, rec_derived);

    // 3–17. Remaining 15 roles.
    let n_sc = FoundScope::Namespace(ns_n);
    let tu_sc = FoundScope::Namespace(tu);
    let checks = [
        RoleExpect::new(Role::Nns, "n", tu_sc, None, Some(ns_n)),
        RoleExpect::new(Role::Base, "Base", n_sc, None, Some(rec_base)),
        RoleExpect::new(Role::MemInit, "Base", cls, Some(Lookup::Injected), Some(rec_base)),
        RoleExpect::new(Role::MemInit, "y", cls, None, Some(field_y)),
        RoleExpect::new(Role::Template, "Tpl", n_sc, Some(Lookup::Qualified), Some(tpl)),
        RoleExpect::new(Role::Member, "bx", cls, Some(Lookup::Member), Some(field_bx)),
        RoleExpect::new(Role::Concept, "C", n_sc, Some(Lookup::Qualified), Some(concept_c)),
        RoleExpect::new(Role::Elaborated, "Base", n_sc, Some(Lookup::Qualified), Some(rec_base)),
        RoleExpect::new(Role::Redecl, "fwd", n_sc, None, Some(fwd_fn)),
        RoleExpect::new(Role::SpecTarget, "Tpl", n_sc, None, Some(tpl)),
        RoleExpect::new(
            Role::UsingDecl,
            "only_using",
            FoundScope::Namespace(ns_u),
            Some(Lookup::Qualified),
            Some(only_using_fn),
        ),
        RoleExpect::new(Role::UsingDirective, "alias_n", tu_sc, None, Some(ns_alias)),
        RoleExpect::new(Role::NamespaceAlias, "n", tu_sc, None, Some(ns_n)),
        RoleExpect::new(Role::Designator, "a", cls, None, Some(field_a)),
        RoleExpect::new(Role::Operator, "+", cls, Some(Lookup::Member), None),
        RoleExpect::new(Role::UdSuffix, "_u", n_sc, Some(Lookup::Unqualified), None),
        RoleExpect::new(
            Role::Label,
            "done",
            FoundScope::Local(LocalScope::Block),
            None,
            Some(find_decl(u, DeclKind::Label, "done")),
        ),
    ];
    for c in &checks {
        let r = find_role(c.role, c.text);
        assert_eq!(r.found_in, c.found_in, "role {:?} ({:?}) found_in", c.role, c.text);
        if let Some(h) = c.how {
            assert_eq!(r.how, h, "role {:?} ({:?}) how", c.role, c.text);
        }
        if let Some(d) = c.referent {
            assert_eq!(r.referent, d, "role {:?} ({:?}) referent", c.role, c.text);
        }
    }
    assert!(!find_role(Role::UdSuffix, "_u").udir_path.directives(u.ast()).is_empty());
}

// ===========================================================================
// Fix Round 1: WA1, WA2, WA3, SF3 (R1, R4, R8, R15), and memoisation (F25)
// ===========================================================================

#[test]
fn assoc_set_enclosing_and_outer_order_independent_wa1() {
    // WA1: a class first added as an enclosing class, base class, member
    // enum's class, or template-template argument's class must STILL be
    // expanded when it is also reached as a type — regardless of operand order.
    let src = r"
namespace base_ns { struct B {}; }
namespace grand_ns { struct Grand {}; }
namespace arg_ns { struct Arg {}; }
namespace tpl_ns { template <class T> struct BaseSpec { T x; }; }
namespace outer_ns {
struct Outer : base_ns::B {
    struct Inner {};
    enum E { e1 = 1 };
    template <class T> struct MemTpl { T x; };
    operator int() const { return 1; }
};
struct DerivedFromSpec : tpl_ns::BaseSpec<arg_ns::Arg> {};
struct Mid : grand_ns::Grand {
    struct MidInner {};
};
struct DerivedFromMid : Mid {};
int operator*(Outer::Inner, Outer) { return 1; }
int operator*(Outer, Outer::Inner) { return 2; }
int operator-(Outer::Inner, Outer) { return 3; }
int operator-(Outer, Outer::Inner) { return 4; }
}
namespace hold_ns { template <template <class> class TT> struct Holder {}; }

outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
void (*fn_io)(outer_ns::Outer::Inner, outer_ns::Outer);
void (*fn_oi)(outer_ns::Outer, outer_ns::Outer::Inner);
outer_ns::DerivedFromSpec ds_v;
tpl_ns::BaseSpec<arg_ns::Arg> bs_v;
outer_ns::Mid::MidInner mi_v;
outer_ns::DerivedFromMid dm_v;
outer_ns::Outer::E oe_v;
hold_ns::Holder<outer_ns::Outer::MemTpl> hm_v;

int use_ops(outer_ns::Outer::Inner i, outer_ns::Outer o) {
    return (i - o) + (o - i) + (i * o) + (o * i);
}
";
    with_unit("assoc_set_enclosing_and_outer_order_independent_wa1", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let outer_ns = find_ns(u, "outer_ns");
        let grand_ns = find_ns(u, "grand_ns");
        let arg_ns = find_ns(u, "arg_ns");
        let rec_b = find_decl(u, DeclKind::CXXRecord, "B");
        let rec_outer = find_decl(u, DeclKind::CXXRecord, "Outer");
        let rec_inner = find_decl(u, DeclKind::CXXRecord, "Inner");
        let rec_grand = find_decl(u, DeclKind::CXXRecord, "Grand");
        let rec_arg = find_decl(u, DeclKind::CXXRecord, "Arg");

        let assert_both_orders = |label: &str, a: QualType, b: QualType| -> AssocSet {
            let fwd = associated_set(u, &[a, b]).as_known().unwrap().clone();
            let rev = associated_set(u, &[b, a]).as_known().unwrap().clone();
            assert_eq!(sorted_assoc(&fwd), sorted_assoc(&rev), "{label}: order-dependent");
            fwd
        };

        // 1. Direct `[Inner, Outer]` vs `[Outer, Inner]`.
        let inner_ty = var_type(u, "iv");
        let outer_ty = var_type(u, "ov");
        let inner_outer = assert_both_orders("Inner/Outer", inner_ty, outer_ty);
        assert!(inner_outer.namespaces.contains(&base_ns), "[Inner, Outer] must include base_ns");
        assert!(inner_outer.namespaces.contains(&outer_ns));
        assert!(inner_outer.classes.contains(&rec_b));
        assert!(inner_outer.classes.contains(&rec_outer));
        assert!(inner_outer.classes.contains(&rec_inner));

        // 2. Function pointer `void(*)(Inner, Outer)` vs `void(*)(Outer, Inner)`.
        let fn_inner_first = associated_set(u, &[var_type(u, "fn_io")]).as_known().unwrap().clone();
        let fn_outer_first = associated_set(u, &[var_type(u, "fn_oi")]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&fn_inner_first), sorted_assoc(&fn_outer_first));
        assert!(fn_inner_first.namespaces.contains(&base_ns));
        assert!(fn_inner_first.classes.contains(&rec_b));

        // 3. Operator walk `i - o`, `o - i`, `i * o`, `o * i` (Kiln WP-3730
        //    cross-check test, WP-191 item 3).
        assert_wp3730_disagreement_cross_check(u, src, base_ns, rec_b);

        // 4. Base class that is a template specialisation.
        let spec_pair = assert_both_orders(
            "DerivedFromSpec/BaseSpec",
            var_type(u, "ds_v"),
            var_type(u, "bs_v"),
        );
        assert!(spec_pair.namespaces.contains(&arg_ns), "BaseSpec<Arg>'s arg must be expanded");
        assert!(spec_pair.classes.contains(&rec_arg));

        // 5. Base class added first as enclosing class (`[Mid::MidInner, DerivedFromMid]`).
        let mid_pair =
            assert_both_orders("MidInner/DerivedFromMid", var_type(u, "mi_v"), var_type(u, "dm_v"));
        assert!(mid_pair.namespaces.contains(&grand_ns), "Mid's base Grand must be walked");
        assert!(mid_pair.classes.contains(&rec_grand));

        // 6. Member enum's enclosing class + outer (`[Outer::E, Outer]`).
        let enum_pair = assert_both_orders("Outer::E/Outer", var_type(u, "oe_v"), outer_ty);
        assert!(enum_pair.namespaces.contains(&base_ns));

        // 7. Template-template argument's enclosing class + outer.
        let ttp_pair =
            assert_both_orders("Holder<Outer::MemTpl>/Outer", var_type(u, "hm_v"), outer_ty);
        assert!(ttp_pair.namespaces.contains(&base_ns));

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

/// Verifies WP-191 item 3's release cross-check at Kiln WP-3730: Kiln's KM1 ADL
/// collector now includes bases of a class first reached as an enclosing class,
/// so both `i - o` / `o - i` and `i * o` / `o * i` yield `Known` with identical
/// sets containing `base_ns` and `B`.
fn assert_wp3730_disagreement_cross_check(u: &Unit<'_>, src: &str, base_ns: DeclId, rec_b: DeclId) {
    for tok in ["-", "*"] {
        let ops = walked_with_text(u, src, tok);
        assert_eq!(ops.len(), 2);
        let raw_rows = op_refs_with_text(u, src, tok);
        assert_eq!(raw_rows.len(), 2);
        for (i, (op, raw)) in ops.iter().zip(&raw_rows).enumerate() {
            let kiln_adl = whole_adl(raw);
            assert!(kiln_adl.namespaces.contains(&base_ns), "op {i} `{tok}` missing base_ns");
            let assoc = op.assoc.as_known().expect("known assoc");
            assert!(assoc.namespaces.contains(&base_ns), "op {i} `{tok}` missing base_ns");
            assert!(assoc.classes.contains(&rec_b), "op {i} `{tok}` missing rec_b");
        }
        assert_eq!(
            sorted_assoc(ops[0].assoc.as_known().unwrap()),
            sorted_assoc(ops[1].assoc.as_known().unwrap()),
            "both operand orders for `{tok}` must have identical assoc sets"
        );
    }
}

#[test]
fn assoc_set_uninstantiated_specialization_unknown_wa2() {
    // WA2: an uninstantiated class template specialisation (`tn::H<int>*`
    // where `template<class T> struct H : bn::B {}`) must yield `Unknown`
    // with a named cause (`assoc/uninstantiated-specialization`), NEVER
    // `Known` with missing bases. Slip does not instantiate templates.
    let src = r"
namespace bn { struct B {}; }
namespace tn {
template <class T> struct H : bn::B {};
}
namespace wn {
template <class T> struct EmptyWrap {};
}
tn::H<int>* uninst_ptr;
wn::EmptyWrap<tn::H<double>> uninst_arg;
tn::H<long> inst_val;
";
    with_unit("assoc_set_uninstantiated_specialization_unknown_wa2", src, |u| {
        let res_ptr = associated_set(u, &[var_type(u, "uninst_ptr")]);
        assert_eq!(res_ptr, AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization));
        assert_eq!(res_ptr.cause_str(), Some("assoc/uninstantiated-specialization"));

        let res_arg = associated_set(u, &[var_type(u, "uninst_arg")]);
        assert_eq!(res_arg, AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization));

        // Positive control: instantiated `tn::H<long>` yields `Known` including `bn` and `B`.
        let bn = find_ns(u, "bn");
        let tn = find_ns(u, "tn");
        let rec_b = find_decl(u, DeclKind::CXXRecord, "B");
        let known = associated_set(u, &[var_type(u, "inst_val")]).as_known().unwrap().clone();
        assert!(known.namespaces.contains(&tn));
        assert!(known.namespaces.contains(&bn));
        assert!(known.classes.contains(&rec_b));
    });
}

#[test]
fn op_using_directive_in_class_with_member_op_kiln_3722() {
    // WA3 (Kiln WP-3722, un-ignored at WP-191 pin `fd3b10ed0`): inside `Y::f`
    // of a class declaring a member `operator+`, with `using namespace D;`,
    // `X::e1 + X::e1` resolves to `D::operator+` through `using namespace D;`.
    let src = r"
namespace X {
enum E { e1 = 1 };
}
namespace D {
int operator+(X::E, X::E) { return 42; }
}
struct Y {
    int operator+(int) const { return 0; }
    int f() const {
        using namespace D;
        return X::e1 + X::e1;
    }
};
";
    with_unit("op_using_directive_in_class_with_member_op_kiln_3722", src, |u| {
        let ns_d = find_ns(u, "D");
        let rows = op_refs_with_text(u, src, "+");
        assert_eq!(rows.len(), 1);
        let udir =
            *rows[0].udir_path.directives(u.ast()).last().expect(
                "Kiln WP-3722: `X::e1 + X::e1` inside `Y::f` must record `using namespace D`",
            );
        assert_eq!(u.ast().using_target(udir), Some(ns_d));

        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        assert!(matches!(
            walked[0].callee,
            OperatorCallee::Function { udir_path, .. } if udir_path.directives(u.ast()).last() == Some(&udir)
        ));
    });
}

#[test]
fn assoc_set_inline_child_namespaces_r1() {
    // SF3 (kills mutant R1): a namespace adds its inline child namespaces
    // (recursively) per `[basic.lookup.argdep]/3`.
    let src = r"
namespace outer {
struct S {};
inline namespace inl1 {
    inline namespace inl2 {}
}
}
outer::S s_v;
";
    with_unit("assoc_set_inline_child_namespaces_r1", src, |u| {
        let ns_outer = find_ns(u, "outer");
        let ns_inl1 = find_ns(u, "inl1");
        let ns_inl2 = find_ns(u, "inl2");
        let set = associated_set(u, &[var_type(u, "s_v")]).as_known().unwrap().clone();
        assert!(set.namespaces.contains(&ns_outer));
        assert!(set.namespaces.contains(&ns_inl1), "direct inline child namespace");
        assert!(set.namespaces.contains(&ns_inl2), "nested inline child namespace");
    });
}

#[test]
fn assoc_set_member_enum_enclosing_class_r4() {
    // SF3 (kills mutant R4): a member enumeration's enclosing class is an
    // associated class per `[basic.lookup.argdep]/3.3`.
    let src = r"
namespace outer_ns {
struct Outer {
    enum Unscoped { u1 = 1 };
    enum class Scoped { s1 = 1 };
};
}
outer_ns::Outer::Unscoped ue_v;
outer_ns::Outer::Scoped se_v;
";
    with_unit("assoc_set_member_enum_enclosing_class_r4", src, |u| {
        let ns_outer = find_ns(u, "outer_ns");
        let rec_outer = find_decl(u, DeclKind::CXXRecord, "Outer");
        let enum_u = find_decl(u, DeclKind::Enum, "Unscoped");
        let enum_s = find_decl(u, DeclKind::Enum, "Scoped");

        let su = associated_set(u, &[var_type(u, "ue_v")]).as_known().unwrap().clone();
        assert!(su.enums.contains(&enum_u));
        assert!(su.classes.contains(&rec_outer), "unscoped member enum's enclosing class");
        assert!(su.namespaces.contains(&ns_outer));

        let ss = associated_set(u, &[var_type(u, "se_v")]).as_known().unwrap().clone();
        assert!(ss.enums.contains(&enum_s));
        assert!(ss.classes.contains(&rec_outer), "scoped member enum's enclosing class");
        assert!(ss.namespaces.contains(&ns_outer));
    });
}

#[test]
fn assoc_set_member_template_enclosing_class_r8() {
    // SF3 (kills mutant R8): a member template used as a template-template
    // argument (and a member class template specialisation) includes its
    // enclosing class per `[basic.lookup.argdep]/3.2`.
    let src = r"
namespace host_ns {
struct Host {
    template <class T> struct MemTpl { T x; };
};
}
namespace hold_ns {
template <template <class> class TT> struct Holder {};
}
hold_ns::Holder<host_ns::Host::MemTpl> ttp_v;
host_ns::Host::MemTpl<int> spec_v;
";
    with_unit("assoc_set_member_template_enclosing_class_r8", src, |u| {
        let ns_host = find_ns(u, "host_ns");
        let ns_hold = find_ns(u, "hold_ns");
        let rec_host = find_decl(u, DeclKind::CXXRecord, "Host");

        let s_ttp = associated_set(u, &[var_type(u, "ttp_v")]).as_known().unwrap().clone();
        assert!(s_ttp.namespaces.contains(&ns_hold));
        assert!(s_ttp.namespaces.contains(&ns_host));
        assert!(
            s_ttp.classes.contains(&rec_host),
            "member template-template argument must include enclosing class Host"
        );

        let s_spec = associated_set(u, &[var_type(u, "spec_v")]).as_known().unwrap().clone();
        assert!(s_spec.namespaces.contains(&ns_host));
        assert!(
            s_spec.classes.contains(&rec_host),
            "member class template specialisation must include enclosing class Host"
        );
    });
}

#[test]
fn dependent_only_operands_walked_r15() {
    // SF3 (kills mutant R15): operator expressions whose ONLY overloadable
    // operands are dependent (no concrete class or enum operand) must still be
    // yielded as `OperatorCallee::Dependent` with `AssocSetResult::Unknown`,
    // while pointer-to-dependent `p + 1` is not overloadable and not yielded.
    let src = r"
template <class T, class... Ts>
auto dep_only(T a, T b, T* p, Ts... ts) {
    auto r1 = a + b;
    auto r2 = a + 1;
    a += 1;
    auto r3 = -a;
    auto r4 = a[0];
    auto r5 = a(1);
    auto r6 = a->x;
    auto r7 = (ts + ...);
    auto ptr = p + 1;
    (void)r1; (void)r2; (void)r3; (void)r4; (void)r5; (void)r6; (void)r7; (void)ptr;
    return 0;
}
";
    with_unit("dependent_only_operands_walked_r15", src, |u| {
        let walked = operator_exprs(u);
        assert_eq!(
            walked.len(),
            8,
            "expected 8 dependent-only operator expressions (`+`, `+`, `+=`, `-`, `[`, `(`, `->`, fold `+`), excluding `p + 1`; got: {walked:#?}"
        );
        let kinds: Vec<OperatorKind> = walked.iter().map(|o| o.kind).collect();
        assert_eq!(
            kinds,
            vec![
                OperatorKind::Binary,
                OperatorKind::Binary,
                OperatorKind::Binary,
                OperatorKind::Unary,
                OperatorKind::Subscript,
                OperatorKind::Call,
                OperatorKind::Arrow,
                OperatorKind::Fold,
            ]
        );
        for op in &walked {
            assert_eq!(op.callee, OperatorCallee::Dependent);
            assert_eq!(op.assoc, AssocSetResult::Unknown(AssocUnknown::DependentOrError));
        }
    });
}

#[test]
fn assoc_set_nested_function_types_memoised() {
    // Notes: nested binary-branching function types `F_k = void(*)(F_{k-1}, F_{k-1})`
    // have `2^25` syntactic paths (depth 50 <= MAX_DEPTH 64). With per-type
    // memoisation and set deduplication, `associated_set` visits each canonical
    // type O(1) times (exact work counter, WP-235).
    use std::fmt::Write as _;

    let mut src = String::from(
        "namespace leaf { struct L {}; }\n\
         using F0 = leaf::L*;\n",
    );
    for k in 1..=25 {
        let _ = writeln!(src, "using F{k} = void(*)(F{}, F{});", k - 1, k - 1);
    }
    src.push_str("F25 f25;\n");

    with_unit("assoc_set_nested_function_types_memoised", &src, |u| {
        let ns_leaf = find_ns(u, "leaf");
        let rec_l = find_decl(u, DeclKind::CXXRecord, "L");
        let t = var_type(u, "f25");
        let (res, work_steps) = slip_kiln::written::associated_set_counted(u, &[t]);
        eprintln!("associated_set(F25) work_steps={work_steps}");
        let set = res.as_known().expect("F25 (depth 50 <= 64) must succeed");
        assert_eq!(set.namespaces, vec![ns_leaf]);
        assert_eq!(set.classes, vec![rec_l]);
        assert!(set.enums.is_empty());
        assert!(
            work_steps <= 220,
            "nested function type F25 took {work_steps} expand_type_cached visits \
             (memoisation regression; expected linear <= 220, measured ~102, unmemoised is > 2^25)"
        );
    });
}

// ===========================================================================
// Fix Round 2: NW1 (WP-3730), SF-A (M8, M3), SF-B (M7), N-e (WP-3722 ns-scope)
// ===========================================================================

// Un-ignored in WP-233: stale ignore; already met at 49015a109 (Kiln WP-3730, `e9d3c6807`).
#[test]
fn detailed_ref_adl_from_kiln_wp_3730() {
    // NW1 (from review probe `zz_d1`): `DetailedRef.adl` copies Kiln's
    // interned `AdlSet`, which is too small at pin `040bc36bf` under Kiln
    // WP-3730 (fixed in Kiln `e9d3c680`): `g(iv, ov)` records
    // `ns=[outer_ns], classes=[Inner, Outer]` without `base_ns` / `B`, even
    // though `operator_exprs` computes the full set for `iv - ov`.
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B { struct Inner { operator int() const; }; operator int() const; };
int g(Outer::Inner, Outer);
int operator-(Outer::Inner, Outer);
}
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
int s1 = g(iv, ov);
int s2 = iv - ov;
";
    with_unit("detailed_ref_adl_from_kiln_wp_3730", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let rec_b = find_decl(u, DeclKind::CXXRecord, "B");
        assert_eq!(u.errors(), 0);

        // Slip's own walk already computes the full set for `iv - ov`.
        let walked = walked_with_text(u, src, "-");
        assert_eq!(walked.len(), 1);
        let walk_set = walked[0].assoc.as_known().expect("known walk assoc");
        assert!(walk_set.namespaces.contains(&base_ns));
        assert!(walk_set.classes.contains(&rec_b));

        // Kiln's `DetailedRef.adl` on `g(iv, ov)` must also include `base_ns` and `B`.
        let g_refs: Vec<DetailedRef> = all_written_refs(u)
            .into_iter()
            .filter(|r| matches!(span_text(u, src, r.name), "g" | "-"))
            .collect();
        let mut saw_adl = false;
        for r in &g_refs {
            if r.adl.is_some() {
                let s = whole_adl(r);
                saw_adl = true;
                assert!(
                    s.namespaces.contains(&base_ns),
                    "DetailedRef.adl (from Kiln) lacks base_ns for {:?}: {:?}",
                    span_text(u, src, r.name),
                    s
                );
                assert!(
                    s.classes.contains(&rec_b),
                    "DetailedRef.adl (from Kiln) lacks B for {:?}: {:?}",
                    span_text(u, src, r.name),
                    s
                );
            }
        }
        assert!(saw_adl, "expected at least one ref carrying DetailedRef.adl");
    });
}

#[test]
fn assoc_set_derives_from_enclosing_and_member_template_arg_m8() {
    // SF-A (from review probe `zz_b3`, kills mutant M8):
    // - A nested class `Outer::Inner : Outer` deriving from its own enclosing
    //   class must walk `Outer`'s bases (`bb::B`), even as a single operand.
    // - `Outer::M<Outer>` must walk `Outer`'s bases via its template argument.
    // - `Outer::M<int>` must NOT include `Outer`'s bases (`bb`).
    let src = r"
namespace bb { struct B {}; }
namespace on {
struct Outer : bb::B { struct Inner; template <class T> struct M {}; };
struct Outer::Inner : Outer {};
}
on::Outer::Inner iv;
on::Outer::M<on::Outer> mo;
on::Outer::M<int> mi;
";
    with_unit("assoc_set_derives_from_enclosing_and_member_template_arg_m8", src, |u| {
        let bb = find_ns(u, "bb");
        let rec_b = find_decl(u, DeclKind::CXXRecord, "B");
        let inner_ty = var_type(u, "iv");
        let m_outer_ty = var_type(u, "mo");
        let m_int_ty = var_type(u, "mi");

        let si = associated_set(u, &[inner_ty]).as_known().unwrap().clone();
        assert!(si.namespaces.contains(&bb), "set(Outer::Inner : Outer) lacks bb");
        assert!(si.classes.contains(&rec_b), "set(Outer::Inner : Outer) lacks B");

        let sm = associated_set(u, &[m_outer_ty]).as_known().unwrap().clone();
        assert!(sm.namespaces.contains(&bb), "set(Outer::M<Outer>) lacks bb");
        assert!(sm.classes.contains(&rec_b), "set(Outer::M<Outer>) lacks B");

        let smi = associated_set(u, &[m_int_ty]).as_known().unwrap().clone();
        assert!(!smi.namespaces.contains(&bb), "over-inclusion: set(Outer::M<int>) contains bb");

        // Order independence across `[iv, mo, mi]` and `[mi, mo, iv]`.
        let fwd = associated_set(u, &[inner_ty, m_outer_ty, m_int_ty]).as_known().unwrap().clone();
        let rev = associated_set(u, &[m_int_ty, m_outer_ty, inner_ty]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&fwd), sorted_assoc(&rev));
        assert!(fwd.namespaces.contains(&bb));
    });
}

#[test]
fn assoc_set_member_pointer_class_bases_m3() {
    // SF-A (from review probe `zz_b5`, kills mutant M3): a pointer-to-member
    // `T X::*` must expand `X` fully (including `X`'s bases and template
    // arguments) as well as the pointee type `T`, independent of operand order.
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B {
    struct Inner {};
    int x;
    void f(Inner);
};
}
namespace a { struct X {}; }
namespace w { template <class T> struct W { int y; }; template <class T> struct UninstW { int y; }; }
int outer_ns::Outer::* pm = nullptr;
int outer_ns::Outer::Inner::* pim = nullptr;
void (outer_ns::Outer::* pmf)(outer_ns::Outer::Inner) = nullptr;
w::W<a::X> wv;
int w::W<a::X>::* pw = nullptr;
int w::UninstW<a::X>::* puw = nullptr;
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
";
    with_unit("assoc_set_member_pointer_class_bases_m3", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let rec_b = find_decl(u, DeclKind::CXXRecord, "B");
        let ns_a = find_ns(u, "a");
        let rec_x = find_decl(u, DeclKind::CXXRecord, "X");

        for v in ["pm", "pmf"] {
            let s = associated_set(u, &[var_type(u, v)]).as_known().unwrap().clone();
            assert!(s.namespaces.contains(&base_ns), "set({v}) lacks base_ns");
            assert!(s.classes.contains(&rec_b), "set({v}) lacks B");
        }

        let spw = associated_set(u, &[var_type(u, "pw")]).as_known().unwrap().clone();
        assert!(spw.namespaces.contains(&ns_a), "set(pw) lacks a");
        assert!(spw.classes.contains(&rec_x), "set(pw) lacks X");
        // Kiln WP-3931 (`37296a0d2`, [dcl.mptr]/1, [temp.inst]/2): forming a
        // pointer-to-member type no longer instantiates `UninstW<a::X>`, so
        // `written_assoc` fails closed with `UninstantiatedSpecialization`.
        assert_eq!(
            associated_set(u, &[var_type(u, "puw")]),
            AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization)
        );

        let ptr_inner_ty = var_type(u, "pim");
        let outer_ty = var_type(u, "ov");
        let ptr_outer_ty = var_type(u, "pm");
        let fwd =
            associated_set(u, &[ptr_inner_ty, outer_ty, ptr_outer_ty]).as_known().unwrap().clone();
        let rev =
            associated_set(u, &[ptr_outer_ty, outer_ty, ptr_inner_ty]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&fwd), sorted_assoc(&rev));
        assert!(fwd.namespaces.contains(&base_ns));

        let inner_ty = var_type(u, "iv");
        let ptr_method_ty = var_type(u, "pmf");
        let ptr_wrap_ty = var_type(u, "pw");
        let fwd2 = associated_set(u, &[ptr_inner_ty, inner_ty, ptr_method_ty, ptr_wrap_ty])
            .as_known()
            .unwrap()
            .clone();
        let rev2 = associated_set(u, &[ptr_wrap_ty, ptr_method_ty, inner_ty, ptr_inner_ty])
            .as_known()
            .unwrap()
            .clone();
        assert_eq!(sorted_assoc(&fwd2), sorted_assoc(&rev2));
        assert!(fwd2.namespaces.contains(&base_ns));
        assert!(fwd2.namespaces.contains(&ns_a));
    });
}

#[test]
fn assoc_set_member_enum_no_enclosing_bases_m7() {
    // SF-B (from review probe `zz_b6`, kills mutant M7): a member enumeration
    // includes its enclosing class, but MUST NOT expand its enclosing class's
    // base classes (nor its enclosing specialisation's template arguments).
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B {
    enum E { e0 };
    enum class F { f0 };
    struct Inner { enum G { g0 }; };
};
}
namespace a { struct X {}; }
namespace w { template <class T> struct W { enum H { h0 }; }; }
outer_ns::Outer::E ev;
outer_ns::Outer::F fv;
outer_ns::Outer::Inner::G gv;
outer_ns::Outer ov;
w::W<a::X>::H hv;
w::W<a::X> wv;
";
    with_unit("assoc_set_member_enum_no_enclosing_bases_m7", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let rec_b = find_decl(u, DeclKind::CXXRecord, "B");
        let outer = find_decl(u, DeclKind::CXXRecord, "Outer");
        let inner = find_decl(u, DeclKind::CXXRecord, "Inner");
        let ns_a = find_ns(u, "a");

        // `Outer::E` and `Outer::F`: include `Outer`, MUST NOT include `base_ns` or `B`.
        for v in ["ev", "fv"] {
            let s = associated_set(u, &[var_type(u, v)]).as_known().unwrap().clone();
            assert!(s.classes.contains(&outer), "set({v}) must include enclosing class Outer");
            assert!(
                !s.namespaces.contains(&base_ns),
                "over-inclusion: set({v}) must not include Outer's base namespace base_ns"
            );
            assert!(
                !s.classes.contains(&rec_b),
                "over-inclusion: set({v}) must not include Outer's base class B"
            );
        }

        // `Outer::Inner::G`: includes `Inner`, MUST NOT include `base_ns` or `B`.
        let sg = associated_set(u, &[var_type(u, "gv")]).as_known().unwrap().clone();
        assert!(sg.classes.contains(&inner));
        assert!(!sg.namespaces.contains(&base_ns));

        // Combined with `Outer` (`ov`) in either order: DOES include `base_ns`.
        let unscoped_ty = var_type(u, "ev");
        let scoped_ty = var_type(u, "fv");
        let nested_ty = var_type(u, "gv");
        let outer_ty = var_type(u, "ov");
        let fwd =
            associated_set(u, &[unscoped_ty, scoped_ty, outer_ty]).as_known().unwrap().clone();
        let rev =
            associated_set(u, &[outer_ty, scoped_ty, unscoped_ty]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&fwd), sorted_assoc(&rev));
        assert!(fwd.namespaces.contains(&base_ns));

        let fwd2 =
            associated_set(u, &[nested_ty, outer_ty, unscoped_ty]).as_known().unwrap().clone();
        let rev2 =
            associated_set(u, &[unscoped_ty, outer_ty, nested_ty]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&fwd2), sorted_assoc(&rev2));
        assert!(fwd2.namespaces.contains(&base_ns));

        // `W<a::X>::H` alone does not include `a`; paired with `W<a::X>` it does.
        let spec_enum_ty = var_type(u, "hv");
        let spec_wrap_ty = var_type(u, "wv");
        let sh = associated_set(u, &[spec_enum_ty]).as_known().unwrap().clone();
        assert!(!sh.namespaces.contains(&ns_a), "over-inclusion: set(W<a::X>::H) contains a");
        let hw_fwd = associated_set(u, &[spec_enum_ty, spec_wrap_ty]).as_known().unwrap().clone();
        let hw_rev = associated_set(u, &[spec_wrap_ty, spec_enum_ty]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&hw_fwd), sorted_assoc(&hw_rev));
        assert!(hw_fwd.namespaces.contains(&ns_a));
    });
}

#[test]
fn op_using_directive_namespace_scope_in_class_with_member_op_kiln_3722() {
    // N-e (Kiln WP-3722): namespace-scope `using namespace D;` visible inside
    // a member function of a class declaring a member `operator+`, where
    // `X::e1 + X::e1` resolves to `D::operator+` through the namespace-scope
    // using-directive. Un-ignored in WP-191 at Kiln pin `fd3b10ed0`.
    let src = r"
namespace X {
enum E { e1 = 1 };
}
namespace D {
int operator+(X::E, X::E) { return 42; }
}
namespace U {
using namespace D;
struct Y {
    int operator+(int) const { return 0; }
    int f() const {
        return X::e1 + X::e1;
    }
};
}
";
    with_unit("op_using_directive_namespace_scope_in_class_with_member_op_kiln_3722", src, |u| {
        let ns_d = find_ns(u, "D");
        let rows = op_refs_with_text(u, src, "+");
        assert_eq!(rows.len(), 1);
        let udir = *rows[0].udir_path.directives(u.ast()).last().expect(
            "Kiln WP-3722: `X::e1 + X::e1` inside `U::Y::f` must record namespace-scope `using namespace D`",
        );
        assert_eq!(u.ast().using_target(udir), Some(ns_d));

        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        assert!(matches!(
            walked[0].callee,
            OperatorCallee::Function { udir_path, .. } if udir_path.directives(u.ast()).last() == Some(&udir)
        ));
    });
}

// ===========================================================================
// Adversarial variant sweep (6 axes across assoc_set & written operators)
// ===========================================================================

/// Finds the anonymous namespace directly enclosed by `parent` (primary context).
fn find_anon_ns_in(u: &Unit<'_>, parent: DeclId) -> DeclId {
    let ast = u.ast();
    let parent_prim = ast.primary_context(parent);
    for raw in 1..=u32::try_from(ast.decls.len()).unwrap() {
        let id = DeclId::new(raw);
        let node = ast.decls.get(id);
        if node.kind() == DeclKind::Namespace
            && node.name().as_ident().is_none()
            && node.ctx().is_some_and(|c| ast.primary_context(c) == parent_prim)
        {
            return ast.primary_context(id);
        }
    }
    panic!("anonymous namespace in {parent:?} not found");
}

#[test]
fn adversarial_include_header_operators_and_assoc() {
    // Axis 1 (Another file / #include): operator & argument types (class,
    // template, base, member-pointer, member-enum, reopened inline namespace)
    // declared in an `#include`d header and called from `main.cpp` (plus an
    // inline operator call inside the header itself).
    let header = r"
namespace base_h { struct BaseH {}; }
namespace arg_h { struct ArgH {}; }
namespace hdr_ns {
inline namespace v1 {
struct OuterH : base_h::BaseH {
    int v;
    struct InnerH;
    enum E { e0 = 1 };
    template <class T> struct MemTpl { T x; };
    OuterH operator+(OuterH r) const { return {{}, v + r.v}; }
    bool operator==(int x) const { return v == x; }
    int operator<=>(int x) const { return v - x; }
};
struct OuterH::InnerH : OuterH {};
template <class T> struct BoxH { T x; int y; };
int operator-(OuterH::InnerH, OuterH) { return 1; }
int operator*(OuterH::E, int k) { return k; }
inline OuterH hdr_add(OuterH a, OuterH b) { return a + b; }
}
}
";
    let main_src = r#"
#include "types_and_ops.hpp"

namespace hdr_ns {
namespace v1 {
struct ReopenedV1 {};
}
inline namespace v2 {}
}

hdr_ns::OuterH::InnerH ih_v;
hdr_ns::OuterH::MemTpl<hdr_ns::OuterH> mo_v;
hdr_ns::OuterH::MemTpl<int> mi_v;
int hdr_ns::OuterH::* pm_h = nullptr;
hdr_ns::BoxH<arg_h::ArgH> bh_v;
int hdr_ns::BoxH<arg_h::ArgH>::* pb_h = nullptr;
hdr_ns::OuterH::E eh_v;
hdr_ns::ReopenedV1 rv1_v;

int run(hdr_ns::OuterH a, hdr_ns::OuterH b, hdr_ns::OuterH::InnerH i, hdr_ns::OuterH::E e) {
    hdr_ns::OuterH c = a + b;
    int d = i - a;
    bool eq = 1 == c;
    bool lt = 2 < c;
    bool neq = c != 3;
    int mul = e * 2;
    int bi = e + hdr_ns::OuterH::e0;
    hdr_ns::OuterH h = hdr_ns::hdr_add(a, b);
    return c.v + d + eq + lt + neq + mul + bi + h.v;
}
"#;
    with_files(
        "adversarial_include_header_operators_and_assoc",
        &[("types_and_ops.hpp", header), ("main.cpp", main_src)],
        |u| {
            let ns_base = find_ns(u, "base_h");
            let ns_arg = find_ns(u, "arg_h");
            let ns_hdr = find_ns(u, "hdr_ns");
            let ns_v1 = find_ns(u, "v1");
            let ns_v2 = find_ns(u, "v2");
            let rec_base = find_decl(u, DeclKind::CXXRecord, "BaseH");
            let rec_arg = find_decl(u, DeclKind::CXXRecord, "ArgH");
            let rec_outer = find_decl(u, DeclKind::CXXRecord, "OuterH");

            // InnerH : OuterH in header -> includes base_h/BaseH + inline closure v1, hdr_ns, v2.
            let si = associated_set(u, &[var_type(u, "ih_v")]).as_known().unwrap().clone();
            assert!(si.namespaces.contains(&ns_base));
            assert!(si.classes.contains(&rec_base));
            assert!(si.namespaces.contains(&ns_hdr));
            assert!(si.namespaces.contains(&ns_v1));
            assert!(si.namespaces.contains(&ns_v2));

            // Member template args across header/main boundary (M8).
            let smo = associated_set(u, &[var_type(u, "mo_v")]).as_known().unwrap().clone();
            assert!(smo.namespaces.contains(&ns_base));
            assert!(smo.classes.contains(&rec_base));
            let smi = associated_set(u, &[var_type(u, "mi_v")]).as_known().unwrap().clone();
            assert!(!smi.namespaces.contains(&ns_base));

            // Member pointers to class & template specialization in header (M3).
            let spm = associated_set(u, &[var_type(u, "pm_h")]).as_known().unwrap().clone();
            assert!(spm.namespaces.contains(&ns_base));
            assert!(spm.classes.contains(&rec_base));
            let spb = associated_set(u, &[var_type(u, "pb_h")]).as_known().unwrap().clone();
            assert!(spb.namespaces.contains(&ns_arg));
            assert!(spb.classes.contains(&rec_arg));

            // Member enum in header: includes OuterH + inline closure, NOT base_h/BaseH (M7).
            let seh = associated_set(u, &[var_type(u, "eh_v")]).as_known().unwrap().clone();
            assert!(seh.classes.contains(&rec_outer));
            assert!(seh.namespaces.contains(&ns_hdr));
            assert!(seh.namespaces.contains(&ns_v1));
            assert!(seh.namespaces.contains(&ns_v2));
            assert!(!seh.namespaces.contains(&ns_base));
            assert!(!seh.classes.contains(&rec_base));

            // Reopened inline namespace in main.cpp without repeating `inline`.
            let srv = associated_set(u, &[var_type(u, "rv1_v")]).as_known().unwrap().clone();
            assert!(srv.namespaces.contains(&ns_v1));
            assert!(srv.namespaces.contains(&ns_hdr));
            assert!(srv.namespaces.contains(&ns_v2));

            // Walked operators across BOTH header and main.cpp must agree with Kiln.
            let mismatches = check_walk_agrees_with_kiln(u);
            assert!(mismatches.is_empty(), "walk/Kiln mismatches across header: {mismatches:#?}");

            let walked = operator_exprs(u);
            // Header: `a + b` in `hdr_add` (1)
            // Main: `a + b`, `i - a`, `1 == c`, `2 < c`, `c != 3`, `e * 2`, built-in `e + e0` (7)
            assert_eq!(walked.len(), 8, "expected 8 operators across header+main, got {walked:#?}");
            let mul_op = walked.iter().find(|o| any_span_text(u, o.op_range) == "*").unwrap();
            let mul_assoc = mul_op.assoc.as_known().unwrap();
            assert!(mul_assoc.classes.contains(&rec_outer));
            assert!(!mul_assoc.namespaces.contains(&ns_base));
        },
    );
}

#[test]
fn adversarial_macro_expansion_operators_and_types() {
    // Axis 2 (Macro expansion): types/operators declared via macro, plus
    // operator calls (`+`, reversed `==`, rewritten `!=`, reversed `<` via
    // `<=>`, built-in enum `+`, cast-parenthesized comma `(void)(m, 4)`)
    // expanded via macro bodies and macro-arg operator tokens.
    let src = r"
namespace base_m { struct BaseM {}; }
#define DECL_OP_TYPE(NS, NAME, BASE) \
namespace NS { \
struct NAME : BASE { \
    int v; \
    enum E { e1 = 1 }; \
    NAME operator+(NAME r) const { return {{}, v + r.v}; } \
    bool operator==(int x) const { return v == x; } \
    int operator<=>(int x) const { return v - x; } \
}; \
NAME operator,(NAME a, int b) { return {{}, a.v + b}; } \
}

DECL_OP_TYPE(mac_ns, MacS, base_m::BaseM)

#define M_ADD(x, y) ((x) + (y))
#define M_EQ(x, y) ((x) == (y))
#define M_NEQ(x, y) ((x) != (y))
#define M_LT(x, y) ((x) < (y))
#define M_APPLY(x, op, y) ((x) op (y))
#define OP_COMMA ,
#define M_CAST_COMMA(m) (void)(m, 4)
#define M_CAST_COMMA2(m, n) (void)(m, n)
#define TWO_CAST_COMMAS(m) ((void)(m, 4), (void)(m, 5))

int mac_ns::MacS::* pm_mac = nullptr;
mac_ns::MacS::E em_mac;

int run(mac_ns::MacS a, mac_ns::MacS b, mac_ns::MacS::E e) {
    mac_ns::MacS c = M_ADD(a, b);
    mac_ns::MacS d = M_APPLY(a, +, b);
    bool eq = M_EQ(1, c);
    bool neq = M_NEQ(c, 1);
    bool lt1 = M_LT(2, c);
    bool lt2 = M_APPLY(2, <, c);
    M_CAST_COMMA(a);
    M_CAST_COMMA2(a, 4);
    TWO_CAST_COMMAS(a);
    (void)(a OP_COMMA 4);
    (void)((a, 4), 5);
    int bi = M_ADD(e, mac_ns::MacS::e1);
    return c.v + d.v + eq + neq + lt1 + lt2 + bi;
}
";
    with_unit("adversarial_macro_expansion_operators_and_types", src, |u| {
        let ns_base = find_ns(u, "base_m");
        let ns_mac = find_ns(u, "mac_ns");
        let rec_base = find_decl(u, DeclKind::CXXRecord, "BaseM");
        let rec_mac = find_decl(u, DeclKind::CXXRecord, "MacS");

        // Member pointer & member enum on macro-declared class.
        let spm = associated_set(u, &[var_type(u, "pm_mac")]).as_known().unwrap().clone();
        assert!(spm.namespaces.contains(&ns_base));
        assert!(spm.classes.contains(&rec_base));
        let sem = associated_set(u, &[var_type(u, "em_mac")]).as_known().unwrap().clone();
        assert!(sem.classes.contains(&rec_mac));
        assert!(sem.namespaces.contains(&ns_mac));
        assert!(!sem.namespaces.contains(&ns_base));

        // Walk/Kiln agreement across every macro-expanded operator.
        let mismatches = check_walk_agrees_with_kiln(u);
        assert!(mismatches.is_empty(), "walk/Kiln mismatches in macro expansion: {mismatches:#?}");

        let walked = operator_exprs(u);
        // 13 overloaded (`M_ADD`, `M_APPLY +`, `M_EQ`, `M_NEQ`, `M_LT`,
        // `M_APPLY <`, `M_CAST_COMMA`, `M_CAST_COMMA2`, both commas in
        // `TWO_CAST_COMMAS`, `OP_COMMA`, and both commas in `(void)((a, 4), 5)`)
        // + 1 built-in enum `+`.
        assert_eq!(walked.len(), 14, "expected 14 macro-expanded ops, got {walked:#?}");

        let rewritten_ops: Vec<&OperatorExpr> =
            walked.iter().filter(|o| o.kind == OperatorKind::RewrittenComparison).collect();
        assert_eq!(rewritten_ops.len(), 4);
        let reversed_count = rewritten_ops
            .iter()
            .filter(|o| {
                matches!(o.callee, OperatorCallee::Function { rewritten: true, reversed: true, .. })
            })
            .count();
        assert_eq!(reversed_count, 3, "M_EQ(1, c), M_LT(2, c), and M_APPLY(2, <, c) are reversed");

        let builtin_ops: Vec<&OperatorExpr> =
            walked.iter().filter(|o| o.callee == OperatorCallee::Builtin).collect();
        assert_eq!(builtin_ops.len(), 1);
        let bi_assoc = builtin_ops[0].assoc.as_known().unwrap();
        assert!(bi_assoc.classes.contains(&rec_mac));
        assert!(!bi_assoc.namespaces.contains(&ns_base));
    });
}

#[test]
fn adversarial_template_instantiation_assoc_and_ops() {
    // Axis 3 (Template / instantiation): class template specialization, member
    // template inside class template specialization, base of template
    // specialization, member pointer to template specialization, member enum
    // & member class (instantiated vs uninstantiated) inside template
    // instantiation, plus hidden-friend operator on specialization.
    let src = r"
namespace grand_t { struct GrandT {}; }
namespace base_t {
template <class T> struct BaseSpec : grand_t::GrandT { T bx; };
}
namespace arg1_t { struct Arg1 {}; }
namespace arg2_t { struct Arg2 {}; }
namespace nbase_t { struct NestedBase {}; }
namespace tpl_t {
template <class T>
struct OuterTpl : base_t::BaseSpec<T> {
    int f;
    enum MemEnum { me = 1 };
    struct Nested : nbase_t::NestedBase {};
    template <class U> struct MemTpl { U u; };
    friend int operator+(OuterTpl a, OuterTpl b) { return a.f + b.f; }
};
struct ConcreteFromTplBase : base_t::BaseSpec<arg1_t::Arg1> {};
template <class T> struct UninstOuter {
    struct UninstNested : nbase_t::NestedBase {};
};
}

tpl_t::OuterTpl<arg1_t::Arg1> outer_spec;
tpl_t::OuterTpl<arg1_t::Arg1>::MemTpl<arg2_t::Arg2> mem_spec;
tpl_t::ConcreteFromTplBase concrete_base;
int tpl_t::OuterTpl<arg1_t::Arg1>::* pm_spec = nullptr;
tpl_t::OuterTpl<arg1_t::Arg1>::MemEnum mem_enum_v;
tpl_t::OuterTpl<arg1_t::Arg1>::Nested inst_nested_v;
tpl_t::UninstOuter<int>::UninstNested* uninst_nested_ptr = nullptr;

int use_spec(tpl_t::OuterTpl<arg1_t::Arg1> a, tpl_t::OuterTpl<arg1_t::Arg1> b) {
    return a + b;
}
";
    with_unit("adversarial_template_instantiation_assoc_and_ops", src, |u| {
        assert_template_instantiation_assoc(u, src);
    });
}

fn assert_template_instantiation_assoc(u: &Unit<'_>, src: &str) {
    let ns_grand = find_ns(u, "grand_t");
    let ns_base = find_ns(u, "base_t");
    let ns_arg1 = find_ns(u, "arg1_t");
    let ns_arg2 = find_ns(u, "arg2_t");
    let nested_base_ns = find_ns(u, "nbase_t");
    let ns_tpl = find_ns(u, "tpl_t");
    let rec_grand = find_decl(u, DeclKind::CXXRecord, "GrandT");
    let rec_arg1 = find_decl(u, DeclKind::CXXRecord, "Arg1");
    let rec_arg2 = find_decl(u, DeclKind::CXXRecord, "Arg2");
    let nested_base_rec = find_decl(u, DeclKind::CXXRecord, "NestedBase");

    // 1. `OuterTpl<Arg1>`: own template arg Arg1, direct base BaseSpec<Arg1>, indirect GrandT.
    let s_outer = associated_set(u, &[var_type(u, "outer_spec")]).as_known().unwrap().clone();
    assert!(s_outer.namespaces.contains(&ns_tpl));
    assert!(s_outer.namespaces.contains(&ns_arg1));
    assert!(s_outer.namespaces.contains(&ns_base));
    assert!(s_outer.namespaces.contains(&ns_grand));
    assert!(s_outer.classes.contains(&rec_arg1));
    assert!(s_outer.classes.contains(&rec_grand));

    // 2. `OuterTpl<Arg1>::MemTpl<Arg2>`: includes Arg2 and enclosing OuterTpl<Arg1>,
    //    MUST NOT include Arg1 or BaseSpec/GrandT or uninstantiated pattern OuterTpl.
    let s_mem = associated_set(u, &[var_type(u, "mem_spec")]).as_known().unwrap().clone();
    assert!(s_mem.namespaces.contains(&ns_tpl));
    assert!(s_mem.namespaces.contains(&ns_arg2));
    assert!(s_mem.classes.contains(&rec_arg2));
    assert!(!s_mem.namespaces.contains(&ns_arg1), "must not include enclosing Arg1");
    assert!(!s_mem.namespaces.contains(&ns_grand), "must not include enclosing base GrandT");
    let outer_pattern = find_decl(u, DeclKind::CXXRecord, "OuterTpl");
    assert!(!s_mem.classes.contains(&outer_pattern), "must not include pattern OuterTpl");

    // 3. `ConcreteFromTplBase : BaseSpec<Arg1>`: includes BaseSpec<Arg1> + GrandT, NOT Arg1.
    let s_conc = associated_set(u, &[var_type(u, "concrete_base")]).as_known().unwrap().clone();
    assert!(s_conc.namespaces.contains(&ns_base));
    assert!(s_conc.namespaces.contains(&ns_grand));
    assert!(s_conc.classes.contains(&rec_grand));
    assert!(!s_conc.namespaces.contains(&ns_arg1), "derived from BaseSpec<Arg1> excludes Arg1");

    // 4. Member pointer `int OuterTpl<Arg1>::*`: expands OuterTpl<Arg1> fully (Arg1 + bases).
    let s_pm = associated_set(u, &[var_type(u, "pm_spec")]).as_known().unwrap().clone();
    assert!(s_pm.namespaces.contains(&ns_arg1));
    assert!(s_pm.namespaces.contains(&ns_base));
    assert!(s_pm.namespaces.contains(&ns_grand));
    assert!(s_pm.classes.contains(&rec_arg1));
    assert!(s_pm.classes.contains(&rec_grand));

    // 5. Member enum `OuterTpl<Arg1>::MemEnum`: excludes Arg1, base_t, grand_t.
    let s_enum = associated_set(u, &[var_type(u, "mem_enum_v")]).as_known().unwrap().clone();
    assert!(s_enum.namespaces.contains(&ns_tpl));
    assert!(!s_enum.namespaces.contains(&ns_arg1));
    assert!(!s_enum.namespaces.contains(&ns_base));
    assert!(!s_enum.namespaces.contains(&ns_grand));

    // 6. Instantiated member class `OuterTpl<Arg1>::Nested` & uninstantiated pointer.
    let s_inst_n = associated_set(u, &[var_type(u, "inst_nested_v")]).as_known().unwrap().clone();
    assert!(s_inst_n.namespaces.contains(&nested_base_ns));
    assert!(s_inst_n.classes.contains(&nested_base_rec));
    assert!(!s_inst_n.namespaces.contains(&ns_arg1));
    assert!(!s_inst_n.namespaces.contains(&ns_base));
    assert_eq!(
        associated_set(u, &[var_type(u, "uninst_nested_ptr")]),
        AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization)
    );

    // 7. Hidden-friend `operator+` on `OuterTpl<Arg1>` agrees with Kiln.
    assert!(check_walk_agrees_with_kiln(u).is_empty());
    let walked = walked_with_text(u, src, "+");
    assert_eq!(walked.len(), 1);
    let op_assoc = walked[0].assoc.as_known().unwrap();
    assert!(op_assoc.namespaces.contains(&ns_arg1));
    assert!(op_assoc.namespaces.contains(&ns_grand));
}

#[test]
fn adversarial_unnamed_and_inline_namespaces() {
    // Axis 4 (Unnamed / inline scopes): top-level anonymous namespace,
    // anonymous namespace inside named namespace, inline namespace inside
    // anonymous namespace, top-level inline namespace, and nested/sibling
    // inline namespaces with ADL operators.
    let src = r"
namespace {
struct AnonTop { int v; };
AnonTop operator+(AnonTop a, AnonTop b) { return {a.v + b.v}; }
inline namespace anon_v1 {
struct InAnonInl { int v; };
InAnonInl operator-(InAnonInl a, InAnonInl b) { return {a.v - b.v}; }
}
}

namespace named {
namespace {
struct AnonInNamed { int v; };
}
inline namespace inl_sib {}
}

inline namespace top_inl {
struct TopInl { int v; };
TopInl operator*(TopInl a, TopInl b) { return {a.v * b.v}; }
}
struct GlobalS {};

namespace lib {
inline namespace v1 {
inline namespace abi {
struct AbiS { int v; };
AbiS operator/(AbiS a, AbiS b) { return {a.v / b.v}; }
}
}
inline namespace v2 {}
}

AnonTop v_anon_top;
InAnonInl v_in_anon_inl;
named::AnonInNamed v_anon_named;
top_inl::TopInl v_top_inl;
GlobalS v_global;
lib::AbiS v_abi;

int run(AnonTop a, InAnonInl b, top_inl::TopInl c, lib::AbiS d) {
    AnonTop r1 = a + a;
    InAnonInl r2 = b - b;
    top_inl::TopInl r3 = c * c;
    lib::AbiS r4 = d / d;
    return r1.v + r2.v + r3.v + r4.v;
}
";
    with_unit("adversarial_unnamed_and_inline_namespaces", src, |u| {
        let tu = u.ast().tu;
        let anon_top = find_anon_ns_in(u, tu);
        let ns_anon_v1 = find_ns(u, "anon_v1");
        let ns_named = find_ns(u, "named");
        let anon_in_named = find_anon_ns_in(u, ns_named);
        let ns_inl_sib = find_ns(u, "inl_sib");
        let ns_top_inl = find_ns(u, "top_inl");
        let ns_lib = find_ns(u, "lib");
        let ns_v1 = find_ns(u, "v1");
        let ns_abi = find_ns(u, "abi");
        let ns_v2 = find_ns(u, "v2");

        // 1. AnonTop: anon_top + its inline child anon_v1, NOT tu (global).
        let s1 = associated_set(u, &[var_type(u, "v_anon_top")]).as_known().unwrap().clone();
        assert!(s1.namespaces.contains(&anon_top));
        assert!(s1.namespaces.contains(&ns_anon_v1));
        assert!(!s1.namespaces.contains(&tu), "anonymous namespace is not inline into global TU");

        // 2. InAnonInl: anon_v1 + enclosing anon_top, NOT tu.
        let s2 = associated_set(u, &[var_type(u, "v_in_anon_inl")]).as_known().unwrap().clone();
        assert!(s2.namespaces.contains(&ns_anon_v1));
        assert!(s2.namespaces.contains(&anon_top));
        assert!(!s2.namespaces.contains(&tu));

        // 3. AnonInNamed: anon_in_named ONLY, NOT named or named::inl_sib.
        let s3 = associated_set(u, &[var_type(u, "v_anon_named")]).as_known().unwrap().clone();
        assert!(s3.namespaces.contains(&anon_in_named));
        assert!(!s3.namespaces.contains(&ns_named), "anonymous namespace is not inline into named");
        assert!(!s3.namespaces.contains(&ns_inl_sib));

        // 4. TopInl <-> GlobalS: top_inl and tu form an inline closure.
        let s4 = associated_set(u, &[var_type(u, "v_top_inl")]).as_known().unwrap().clone();
        assert!(s4.namespaces.contains(&ns_top_inl));
        assert!(s4.namespaces.contains(&tu));
        let s5 = associated_set(u, &[var_type(u, "v_global")]).as_known().unwrap().clone();
        assert!(s5.namespaces.contains(&tu));
        assert!(s5.namespaces.contains(&ns_top_inl));

        // 5. lib::v1::abi::AbiS: closure includes abi, v1, lib, and sibling inline child v2.
        let s6 = associated_set(u, &[var_type(u, "v_abi")]).as_known().unwrap().clone();
        assert!(s6.namespaces.contains(&ns_abi));
        assert!(s6.namespaces.contains(&ns_v1));
        assert!(s6.namespaces.contains(&ns_lib));
        assert!(s6.namespaces.contains(&ns_v2));

        // 6. All 4 operators in unnamed/inline scopes agree with Kiln.
        assert!(check_walk_agrees_with_kiln(u).is_empty());
        assert_eq!(operator_exprs(u).len(), 4);
    });
}

#[test]
fn adversarial_deep_nesting_and_diamond_bases() {
    // Axis 5 (Nesting): deeply nested classes inside nested namespaces
    // (verifying exact enclosing-class / member-enum / member-template-arg
    // boundaries) plus virtual and non-virtual diamond base inheritance in
    // member pointers.
    let src = r"
namespace b1 { struct B1 {}; }
namespace b2 { struct B2 {}; }
namespace b3 { struct B3 {}; }
namespace n1 {
namespace n2 {
struct L1 : b1::B1 {
    struct L2 : b2::B2 {
        struct L3 : b3::B3 {
            enum DeepE { de = 1 };
            enum class DeepScoped { ds = 1 };
            template <class T> struct DeepTpl { T t; };
        };
    };
};
}
}

namespace top_d { struct Top { int t; }; }
namespace left_d { struct Left : virtual top_d::Top { int l; }; }
namespace right_d { struct Right : virtual top_d::Top { int r; }; }
namespace bot_d {
struct Diamond : left_d::Left, right_d::Right { int d; };
struct NVLeft : top_d::Top {};
struct NVRight : top_d::Top {};
struct NVDiamond : NVLeft, NVRight { int x; };
}

n1::n2::L1::L2::L3::DeepE de_v;
n1::n2::L1::L2::L3::DeepScoped ds_v;
n1::n2::L1::L2::L3::DeepTpl<n1::n2::L1::L2> dt_l2;
n1::n2::L1::L2::L3::DeepTpl<int> dt_int;
n1::n2::L1::L2::L3 l3_v;
int bot_d::Diamond::* pm_vdiamond = nullptr;
int bot_d::NVDiamond::* pm_nvdiamond = nullptr;
";
    with_unit("adversarial_deep_nesting_and_diamond_bases", src, |u| {
        let base_ns_1 = find_ns(u, "b1");
        let base_ns_2 = find_ns(u, "b2");
        let base_ns_3 = find_ns(u, "b3");
        let outer_ns_1 = find_ns(u, "n1");
        let inner_ns_2 = find_ns(u, "n2");
        let base_cls_2 = find_decl(u, DeclKind::CXXRecord, "B2");
        let base_cls_3 = find_decl(u, DeclKind::CXXRecord, "B3");
        let level_1 = find_decl(u, DeclKind::CXXRecord, "L1");
        let level_2 = find_decl(u, DeclKind::CXXRecord, "L2");
        let level_3 = find_decl(u, DeclKind::CXXRecord, "L3");

        // 1. Deep member enums: include L3 and n2 ONLY (no L2/L1, no b1/b2/b3, no n1).
        for v in ["de_v", "ds_v"] {
            let s = associated_set(u, &[var_type(u, v)]).as_known().unwrap().clone();
            assert!(s.classes.contains(&level_3));
            assert!(s.namespaces.contains(&inner_ns_2));
            assert!(!s.classes.contains(&level_2));
            assert!(!s.classes.contains(&level_1));
            assert!(!s.namespaces.contains(&base_ns_3));
            assert!(!s.namespaces.contains(&base_ns_2));
            assert!(!s.namespaces.contains(&base_ns_1));
            assert!(!s.namespaces.contains(&outer_ns_1));
        }

        // 2. `L1::L2::L3::DeepTpl<L1::L2>`: includes L3 (enclosing), plus via template arg
        //    L2: L2, L1 (L2's enclosing), and b2/B2 (L2's base); NOT b3 or b1.
        let s_dt = associated_set(u, &[var_type(u, "dt_l2")]).as_known().unwrap().clone();
        assert!(s_dt.classes.contains(&level_3));
        assert!(s_dt.classes.contains(&level_2));
        assert!(s_dt.classes.contains(&level_1));
        assert!(s_dt.classes.contains(&base_cls_2));
        assert!(s_dt.namespaces.contains(&base_ns_2));
        assert!(s_dt.namespaces.contains(&inner_ns_2));
        assert!(!s_dt.namespaces.contains(&base_ns_3));
        assert!(!s_dt.namespaces.contains(&base_ns_1));

        // 3. `L1::L2::L3::DeepTpl<int>`: includes L3 and n2, NOT b3/b2/b1.
        let s_dti = associated_set(u, &[var_type(u, "dt_int")]).as_known().unwrap().clone();
        assert!(s_dti.classes.contains(&level_3));
        assert!(s_dti.namespaces.contains(&inner_ns_2));
        assert!(!s_dti.namespaces.contains(&base_ns_3));
        assert!(!s_dti.namespaces.contains(&base_ns_2));
        assert!(!s_dti.namespaces.contains(&base_ns_1));

        // 4. `L1::L2::L3`: includes L3, L2 (enclosing), b3/B3 (base); NOT L1, b2, b1.
        let s_l3 = associated_set(u, &[var_type(u, "l3_v")]).as_known().unwrap().clone();
        assert!(s_l3.classes.contains(&level_3));
        assert!(s_l3.classes.contains(&level_2));
        assert!(s_l3.classes.contains(&base_cls_3));
        assert!(s_l3.namespaces.contains(&base_ns_3));
        assert!(!s_l3.classes.contains(&level_1));
        assert!(!s_l3.namespaces.contains(&base_ns_2));
        assert!(!s_l3.namespaces.contains(&base_ns_1));

        // 5. Virtual & non-virtual diamond bases in member pointers: all bases collected,
        //    each class/namespace appears at most once (deduplicated).
        let ns_top = find_ns(u, "top_d");
        let ns_left = find_ns(u, "left_d");
        let ns_right = find_ns(u, "right_d");
        let ns_bot = find_ns(u, "bot_d");
        let rec_top = find_decl(u, DeclKind::CXXRecord, "Top");

        let virtual_diamond =
            associated_set(u, &[var_type(u, "pm_vdiamond")]).as_known().unwrap().clone();
        for ns in [ns_bot, ns_left, ns_right, ns_top] {
            assert_eq!(virtual_diamond.namespaces.iter().filter(|&&x| x == ns).count(), 1);
        }
        assert_eq!(virtual_diamond.classes.iter().filter(|&&x| x == rec_top).count(), 1);

        let nonvirtual_diamond =
            associated_set(u, &[var_type(u, "pm_nvdiamond")]).as_known().unwrap().clone();
        assert_eq!(nonvirtual_diamond.namespaces.iter().filter(|&&x| x == ns_top).count(), 1);
        assert_eq!(nonvirtual_diamond.namespaces.iter().filter(|&&x| x == ns_bot).count(), 1);
        assert_eq!(nonvirtual_diamond.classes.iter().filter(|&&x| x == rec_top).count(), 1);
    });
}

#[test]
fn adversarial_both_orders_operands_rewritten_and_bases() {
    // Axis 6 (Both orders): reversed operand order (`a + b` vs `b + a` and
    // member enum + enclosing class), reversed rewritten `<=>` operands with
    // BOTH primitive and custom ordering return types (secondary overloaded
    // comparison with `0`), and base classes declared in reversed order.
    let src = r"
namespace base_a { struct BaseA {}; }
namespace base_b { struct BaseB {}; }
namespace ord_ns {
struct OrdRes {
    int cmp;
    bool operator<(int z) const { return cmp < z; }
    bool operator>(int z) const { return cmp > z; }
};
bool operator<(int z, OrdRes r) { return z < r.cmp; }
bool operator>(int z, OrdRes r) { return z > r.cmp; }
}
namespace ops_o {
struct Outer : base_a::BaseA {
    int v;
    struct Inner {};
    enum E { e1 = 1 };
    bool operator==(int x) const { return v == x; }
    ord_ns::OrdRes operator<=>(int x) const { return {v - x}; }
};
int operator+(Outer::Inner, Outer) { return 1; }
int operator+(Outer, Outer::Inner) { return 2; }
int operator-(Outer::E, Outer) { return 3; }
int operator-(Outer, Outer::E) { return 4; }
struct D_AB : base_a::BaseA, base_b::BaseB { int x; };
struct D_BA : base_b::BaseB, base_a::BaseA { int x; };
}

int ops_o::D_AB::* pm_ab = nullptr;
int ops_o::D_BA::* pm_ba = nullptr;
ops_o::D_AB v_ab;
ops_o::D_BA v_ba;

int run(ops_o::Outer o, ops_o::Outer::Inner i, ops_o::Outer::E e) {
    int p1 = i + o;
    int p2 = o + i;
    int m1 = e - o;
    int m2 = o - e;
    bool c1 = o < 5;
    bool c2 = 5 < o;
    bool c3 = o > 5;
    bool c4 = 5 > o;
    bool n1 = o != 5;
    bool n2 = 5 != o;
    return p1 + p2 + m1 + m2 + c1 + c2 + c3 + c4 + n1 + n2;
}
";
    with_unit("adversarial_both_orders_operands_rewritten_and_bases", src, |u| {
        assert_both_orders_results(u, src);
    });
}

/// Part 4 of `assert_both_orders_results`: `<` and `>` rewritten via `<=>`.
fn assert_rewritten_lt_gt(u: &Unit<'_>, src: &str, ord_ns: DeclId) {
    // 4. `<` and `>` rewritten via `<=>` returning `OrdRes` each produce 2 entries
    //    per expression (primary `<=>` + secondary `<`/`>` on `OrdRes` vs `0`).
    //    WP-191 fix round 2 MF-A: the primary is the MEMBER `Outer::operator<=>`
    //    (non-member ADL ran), `Known` in both orders; the non-reversed
    //    secondary is the member `OrdRes::operator<`, `Known` with `ord_ns`;
    //    the reversed one `0 < r` the non-member `ord_ns::operator<(int,
    //    OrdRes)`, `Known` with `ord_ns`. The member rows carried no ADL set
    //    until the pin `76435783a` (§18.13.7, K3: `Unknown(NoKilnSet)`); Kiln
    //    WP-3791 records the non-member set on them (WP-218). Each secondary's set is exactly
    //    `{OrdRes}` in `ord_ns` (its other operand is `0`).
    let ord_set = exact_assoc(&[ord_ns], &[find_decl(u, DeclKind::CXXRecord, "OrdRes")]);
    for tok in ["<", ">"] {
        let ops = walked_with_text(u, src, tok);
        assert_eq!(ops.len(), 4, "expected 2x2 entries (primary + secondary) for `{tok}`");
        let is_spaceship =
            |d: DeclId| u.ast().decls.get(d).name().as_operator() == Some(OO::Spaceship);
        let count_primary = |want_rev: bool| {
            ops.iter()
                .filter(|o| {
                    matches!(
                        o.callee,
                        OperatorCallee::Function { decl, rewritten: true, reversed, how: Lookup::Member, .. }
                            if reversed == want_rev && is_spaceship(decl)
                    ) && o.assoc.as_known().is_some()
                })
                .count()
        };
        let secondary_known = ops
            .iter()
            .filter(|o| {
                matches!(o.callee, OperatorCallee::Function { decl, how, .. } if how != Lookup::Member && !is_spaceship(decl))
                    && o.assoc.as_known().is_some_and(|a| sorted_assoc(a) == ord_set)
            })
            .count();
        let secondary_member = ops
            .iter()
            .filter(|o| {
                matches!(
                    o.callee,
                    OperatorCallee::Function { decl, how: Lookup::Member, .. } if !is_spaceship(decl)
                ) && o.assoc.as_known().is_some_and(|a| sorted_assoc(a) == ord_set)
            })
            .count();
        assert_eq!(count_primary(false), 1, "expected 1 non-reversed primary `<=>` for `{tok}`");
        assert_eq!(count_primary(true), 1, "expected 1 reversed primary `<=>` for `{tok}`");
        assert_eq!(secondary_known, 1, "expected 1 non-member secondary for `{tok}`: {ops:#?}");
        assert_eq!(secondary_member, 1, "expected 1 member secondary for `{tok}`: {ops:#?}");
    }
}

fn assert_both_orders_results(u: &Unit<'_>, src: &str) {
    let first_base_ns = find_ns(u, "base_a");
    let second_base_ns = find_ns(u, "base_b");
    let ord_ns = find_ns(u, "ord_ns");
    let first_base_rec = find_decl(u, DeclKind::CXXRecord, "BaseA");
    let second_base_rec = find_decl(u, DeclKind::CXXRecord, "BaseB");

    // 1. Reversed base declaration order (`D_AB` vs `D_BA`, direct and member-pointer).
    let val_ab = associated_set(u, &[var_type(u, "v_ab")]).as_known().unwrap().clone();
    let val_ba = associated_set(u, &[var_type(u, "v_ba")]).as_known().unwrap().clone();
    for s in [&val_ab, &val_ba] {
        assert!(s.namespaces.contains(&first_base_ns));
        assert!(s.namespaces.contains(&second_base_ns));
        assert!(s.classes.contains(&first_base_rec));
        assert!(s.classes.contains(&second_base_rec));
    }
    assert_eq!(sorted_assoc(&val_ab).0, sorted_assoc(&val_ba).0);

    let memptr_ab = associated_set(u, &[var_type(u, "pm_ab")]).as_known().unwrap().clone();
    let memptr_ba = associated_set(u, &[var_type(u, "pm_ba")]).as_known().unwrap().clone();
    assert_eq!(sorted_assoc(&memptr_ab).0, sorted_assoc(&memptr_ba).0);
    assert!(memptr_ab.namespaces.contains(&first_base_ns));
    assert!(memptr_ab.namespaces.contains(&second_base_ns));

    // 2. Walk/Kiln agreement across all forward & reversed operators.
    let mismatches = check_walk_agrees_with_kiln(u);
    assert!(
        mismatches.is_empty(),
        "walk/Kiln mismatches on reversed/rewritten operators: {mismatches:#?}"
    );

    // 3. Reversed operand order: Slip's own `associated_set` is order-independent
    //    for `[Outer::Inner, Outer]` and `[Outer::E, Outer]`. On `operator_exprs`
    //    at Kiln pin `fd3b10ed0`, `i + o` and `e - o` hit Kiln WP-3730 (Kiln's
    //    KM1 ADL set omits `base_a`/`BaseA` when `Outer` is first reached as an
    //    enclosing class), so WP-191's release cross-check MUST fail closed with
    //    `AssocUnknown::KilnWalkDisagreement` on `ops[0]` while `ops[1]` (`o + i`,
    //    `o - e`) is `Known` and contains `base_a` and `BaseA`.
    let outer_ty = find_decl(u, DeclKind::ParmVar, "o");
    let inner_ty = find_decl(u, DeclKind::ParmVar, "i");
    let enum_ty = find_decl(u, DeclKind::ParmVar, "e");
    let ty_of = |d: DeclId| u.ast().decls.get(d).ty().unwrap();
    for (label, a, b) in [("Inner/Outer", inner_ty, outer_ty), ("E/Outer", enum_ty, outer_ty)] {
        let ab = associated_set(u, &[ty_of(a), ty_of(b)]).as_known().unwrap().clone();
        let ba = associated_set(u, &[ty_of(b), ty_of(a)]).as_known().unwrap().clone();
        assert_eq!(sorted_assoc(&ab), sorted_assoc(&ba), "walk assoc order-dependent for {label}");
        assert!(ab.namespaces.contains(&first_base_ns));
        assert!(ab.classes.contains(&first_base_rec));
    }
    for tok in ["+", "-"] {
        let ops = walked_with_text(u, src, tok);
        assert_eq!(ops.len(), 2, "expected 2 `{tok}` ops");
        let raw_rows = op_refs_with_text(u, src, tok);
        assert_eq!(raw_rows.len(), 2);
        for (i, (op, raw)) in ops.iter().zip(&raw_rows).enumerate() {
            let kiln_adl = whole_adl(raw);
            assert!(kiln_adl.namespaces.contains(&first_base_ns), "op {i} `{tok}`");
            let known = op.assoc.as_known().expect("known assoc at WP-3730");
            assert!(known.namespaces.contains(&first_base_ns));
            assert!(known.classes.contains(&first_base_rec));
        }
        assert_eq!(
            sorted_assoc(ops[0].assoc.as_known().unwrap()),
            sorted_assoc(ops[1].assoc.as_known().unwrap()),
            "both operand orders for `{tok}` must agree at WP-3730"
        );
    }

    // 4. See `assert_rewritten_lt_gt`.
    assert_rewritten_lt_gt(u, src, ord_ns);

    // 5. `o != 5` (non-reversed) vs `5 != o` (reversed): both select the member
    //    `Outer::operator==` rewritten, so both sets were `Unknown(NoKilnSet)`
    //    until the pin `76435783a` (K3); from Kiln WP-3791 both are `Known`
    //    with `Outer`'s namespace (WP-218).
    let ops_o = find_ns(u, "ops_o");
    let neqs = walked_with_text(u, src, "!=");
    assert_eq!(neqs.len(), 2);
    assert!(matches!(
        neqs[0].callee,
        OperatorCallee::Function { rewritten: true, reversed: false, .. }
    ));
    assert!(matches!(
        neqs[1].callee,
        OperatorCallee::Function { rewritten: true, reversed: true, .. }
    ));
    // Exactly `{Outer, BaseA}` in `{ops_o, base_a}`: `Outer`'s base and its namespace are
    // associated too ([basic.lookup.argdep]/3.2); `5` adds nothing.
    let want = exact_assoc(
        &[ops_o, find_ns(u, "base_a")],
        &[find_decl(u, DeclKind::CXXRecord, "Outer"), find_decl(u, DeclKind::CXXRecord, "BaseA")],
    );
    for n in &neqs {
        assert_eq!(known_assoc(n), want, "{n:#?}");
    }
}

#[test]
#[ignore = "a measure: --ignored --nocapture"]
fn operator_walk_cost_100k() {
    use std::fmt::Write as _;
    use std::time::Instant;
    let mut src = String::from(
        "namespace n {\nstruct S { int v; S operator+(S r) const { return {v + r.v}; } };\n\
         enum E { A = 1, B = 2 };\n}\nint f(n::S a, n::S b, n::E e) {\nint acc = 0;\n",
    );
    // 50,000 overloaded `+` + 50,000 built-in enum `+` = 100,000 operator expressions.
    for _ in 0..50_000 {
        let _ = writeln!(src, "acc += (a + b).v + (e + n::B);");
    }
    src.push_str("return acc;\n}\n");
    with_unit("operator_walk_cost_100k", &src, |u| {
        let t0 = Instant::now();
        let ops = operator_exprs(u);
        let dt = t0.elapsed();
        eprintln!("operator_exprs walked {} ops in {:.4}s", ops.len(), dt.as_secs_f64());
        assert_eq!(ops.len(), 100_000);
    });
}

// ===========================================================================
// WP-191 item 2 & item 3 tests: REF_BUILTIN, Decision 4 (09 §20), SF1
// ===========================================================================

#[test]
fn wp191_ref_builtin_enum_no_entity() {
    // WP-191 item 2 (`REF_BUILTIN = 64`) & WP-176 SF2 (`all_dependent_names`):
    // a built-in operator candidate on an enumeration operand carries
    // `REF_BUILTIN` (`how=builtin`, `entity=None`, `adl` populated) in Kiln's
    // `written_refs`, maps to `OperatorCallee::Builtin` with `Known` assoc
    // containing the enum and its namespace, makes NO entity in `written_refs`
    // or `all_written_refs`, and is EXCLUDED from `dependent_names` and
    // `all_dependent_names`.
    use slip_kiln::kiln::ast::written_refs::{REF_BUILTIN, RefLookup, RefRole};
    use slip_kiln::written::dependent_names;

    let src = r"
namespace en {
enum E { e1 = 1, e2 = 2 };
}
int f(en::E a, en::E b) {
    int s = a + b;
    int t = ~a;
    bool eq = (a == b);
    return s + t + (eq ? 1 : 0);
}
";
    with_unit("wp191_ref_builtin_enum_no_entity", src, |u| {
        let ns_en = find_ns(u, "en");
        let enum_e = find_decl(u, DeclKind::Enum, "E");

        // 1. Raw Kiln `written_refs` has `REF_BUILTIN` rows for `+`, `~`, `==`
        //    with `how=Builtin` and `entity=None`.
        let raw_builtins: Vec<_> =
            u.ast().written_refs.iter().filter(|(_, e)| (e.flags & REF_BUILTIN) != 0).collect();
        assert_eq!(
            raw_builtins.len(),
            3,
            "expected 3 REF_BUILTIN rows (`+`, `~`, `==`): {raw_builtins:?}"
        );
        for (_, e) in &raw_builtins {
            assert_eq!(e.role, RefRole::Operator);
            assert_eq!(e.how, RefLookup::Builtin);
            assert!(e.entity.is_none(), "REF_BUILTIN must have no entity");
            assert!(e.found.is_none(), "REF_BUILTIN must have no found decl");
        }

        // 2. `written_refs` and `all_written_refs` emit NO entity for those
        //    operator tokens.
        for r in written_refs(u) {
            assert_ne!(r.role, Role::Operator);
        }
        assert!(
            all_written_refs(u).iter().all(|r| r.role != Role::Operator),
            "built-in enum operators must make no entity in all_written_refs"
        );

        // 3. `dependent_names` and `all_dependent_names` (SF2) exclude all
        //    `REF_BUILTIN` rows.
        assert!(dependent_names(u).is_empty(), "no dependent names expected");
        assert!(
            all_dependent_names(u).is_empty(),
            "SF2: all_dependent_names must exclude REF_BUILTIN entries"
        );

        // 4. `operator_exprs` yields all 3 built-in operators with `Builtin`
        //    callee and `Known` assoc containing `en` and `E`.
        let walked = operator_exprs(u);
        assert_eq!(walked.len(), 3, "expected 3 built-in enum operators: {walked:#?}");
        for op in &walked {
            assert_eq!(op.callee, OperatorCallee::Builtin);
            assert!(op.spec.is_none());
            let assoc = op.assoc.as_known().expect("known assoc for built-in enum op");
            assert!(assoc.namespaces.contains(&ns_en));
            assert!(assoc.enums.contains(&enum_e));
        }
    });
}

#[test]
fn wp191_operator_udir_unknown_refused_09_s20() {
    // WP-191 Decision 4 & Item 3 (`docs/design/09-namespace-migration.md` §20
    // `operator-udir-unknown-refused`, Kiln WP-3722):
    // `legacy::ops::operator==(other::P, other::P)`, `using namespace ops;` in
    // `legacy`, used inside `legacy::Box`, which declares a member `operator==`.
    // At Kiln pin `fd3b10ed0`, Kiln #962 (WP-3722) records `using_directive`
    // pointing to `legacy::ops` even inside a class with a member `operator==`,
    // so `operator-udir-unknown-refused` achieves its post-pin expectation
    // (provenance known, not unknown).
    let src = r"
namespace other {
struct P { int v; };
}
namespace legacy {
namespace ops {
bool operator==(other::P a, other::P b) { return a.v == b.v; }
}
using namespace ops;
struct Box {
    int x;
    bool operator==(const Box& o) const { return x == o.x; }
    bool same(other::P a, other::P b) const {
        return a == b;
    }
};
}
";
    with_unit("wp191_operator_udir_unknown_refused_09_s20", src, |u| {
        let ns_ops = find_ns(u, "ops");
        let ns_other = find_ns(u, "other");
        let rec_p = find_decl(u, DeclKind::CXXRecord, "P");

        // Find the `a == b` operator row (not `x == o.x` which is built-in int==int).
        let rows = op_refs_with_text(u, src, "==");
        assert_eq!(rows.len(), 1, "expected 1 overloaded `==` row (`a == b`), got {rows:#?}");
        let udir = *rows[0].udir_path.directives(u.ast()).last().expect(
            "Kiln WP-3722: `a == b` inside `legacy::Box` must record `using namespace ops;`",
        );
        assert_eq!(u.ast().using_target(udir), Some(ns_ops));

        let walked = walked_with_text(u, src, "==");
        assert_eq!(walked.len(), 1);
        assert!(matches!(
            walked[0].callee,
            OperatorCallee::Function {
                udir_path,
                ..
            } if udir_path.directives(u.ast()).last() == Some(&udir)
        ));
        let assoc = walked[0].assoc.as_known().expect("known assoc for `a == b`");
        assert!(assoc.namespaces.contains(&ns_other));
        assert!(assoc.classes.contains(&rec_p));
    });
}

#[test]
fn wp191_template_instantiation_operators_sf1() {
    // WP-191 item 3 / WP-176 SF1 (Kiln WP-3704 / KS9 §21.2 instantiated extents):
    // Operators inside template instantiations (both function template and
    // class template member instantiations, covering both overloaded ADL
    // operators and built-in enum operators) MUST be emitted by
    // `operator_exprs` with `spec == Some(spec_decl)` and cross-checked against
    // Kiln's `SpecRef` rows, without duplicating non-dependent pattern ops.
    let src = r"
namespace m {
struct S { int v; };
int operator+(S a, S b) { return a.v + b.v; }
enum E { e1 = 1, e2 = 2 };
}
template <class T>
int combine(T a, T b) {
    m::S fixed{1};
    int non_dep = fixed + fixed;
    return non_dep + (a + b);
}
template <class T>
struct Box {
    int run(T a, T b) const { return a + b; }
};
int caller(m::S s, m::E e) {
    Box<m::S> bs;
    Box<m::E> be;
    return combine(s, s) + combine(e, e) + bs.run(s, s) + be.run(e, e);
}
";
    with_unit("wp191_template_instantiation_operators_sf1", src, |u| {
        let ns_m = find_ns(u, "m");
        let rec_s = find_decl(u, DeclKind::CXXRecord, "S");
        let enum_e = find_decl(u, DeclKind::Enum, "E");
        let op_plus_s = {
            let ast = u.ast();
            (1..=u32::try_from(ast.decls.len()).unwrap())
                .map(DeclId::new)
                .find(|&id| {
                    let n = ast.decls.get(id);
                    n.kind() == DeclKind::Function && n.name().as_operator() == Some(OO::Plus)
                })
                .map(|id| ast.first(id))
                .expect("m::operator+")
        };

        let walked = operator_exprs(u);

        // Pattern operators (`spec.is_none()`):
        // - `fixed + fixed` inside `combine<T>` (concrete, non-dependent)
        // - `non_dep + (a + b)` inside `combine<T>` (dependent RHS)
        // - `a + b` inside `combine<T>` (dependent)
        // - `a + b` inside `Box<T>::run` (dependent)
        let pattern_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_none()).collect();
        assert_eq!(
            pattern_ops.len(),
            4,
            "expected 4 pattern ops (`fixed + fixed`, `non_dep + (a + b)`, `combine`'s `a + b`, `Box::run`'s `a + b`), got: {pattern_ops:#?}"
        );
        assert_eq!(
            pattern_ops
                .iter()
                .filter(|o| matches!(o.callee, OperatorCallee::Function { decl, .. } if decl == op_plus_s))
                .count(),
            1,
            "`fixed + fixed` in pattern appears once (not duplicated by instantiations)"
        );
        assert_eq!(pattern_ops.iter().filter(|o| o.callee == OperatorCallee::Dependent).count(), 3);

        // Instantiation operators (`spec.is_some()`):
        // - `combine<m::S>`: `a + b` -> `m::operator+(S, S)`
        // - `combine<m::E>`: `a + b` -> `Builtin` (with `en`/`E` assoc)
        // - `Box<m::S>::run`: `a + b` -> `m::operator+(S, S)`
        // - `Box<m::E>::run`: `a + b` -> `Builtin`
        let inst_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_some()).collect();
        assert_eq!(
            inst_ops.len(),
            4,
            "expected 4 instantiated dependent ops (2 for S, 2 for E), got: {inst_ops:#?}"
        );

        let fn_insts: Vec<_> = inst_ops
            .iter()
            .filter(
                |o| matches!(o.callee, OperatorCallee::Function { decl, .. } if decl == op_plus_s),
            )
            .collect();
        assert_eq!(fn_insts.len(), 2, "combine<S> and Box<S>::run call m::operator+");
        for op in fn_insts {
            let assoc = op.assoc.as_known().expect("known assoc for S + S in instantiation");
            assert!(assoc.namespaces.contains(&ns_m));
            assert!(assoc.classes.contains(&rec_s));
        }

        let builtin_insts: Vec<_> =
            inst_ops.iter().filter(|o| o.callee == OperatorCallee::Builtin).collect();
        assert_eq!(builtin_insts.len(), 2, "combine<E> and Box<E>::run use built-in E + E");
        for op in builtin_insts {
            let assoc = op.assoc.as_known().expect("known assoc for E + E in instantiation");
            assert!(assoc.namespaces.contains(&ns_m));
            assert!(assoc.enums.contains(&enum_e));
        }

        assert!(check_walk_agrees_with_kiln(u).is_empty());
    });
}

// ===========================================================================
// WP-191 FR1 — MF1/MF2/MF3, SF2 (M8), SF4, reviewer probes, and adversarial
// variants (direct + through a macro)
// ===========================================================================

#[test]
fn wp191_phase2_using_directive_m8() {
    // WP-191 SF2 (kills M8): Phase 2 `SpecRef` rows MUST preserve `r.udir` on
    // instantiated templates (both member templates in a class declaring a
    // member `operator==` and free function templates inside a namespace with
    // `using namespace ops;`). Also covers reviewer `zz_udir` shapes (`inl`,
    // `ool`, `Nested::n`, `lam`, `tm`).
    let src = r"
namespace other { struct P { int v; }; }
namespace legacy {
namespace ops { bool operator==(other::P, other::P) { return true; } }
using namespace ops;
struct Box {
    int x;
    bool operator==(const Box&) const { return true; }
    bool inl(other::P a, other::P b) const { return a == b; }
    bool ool(other::P a, other::P b) const;
    struct Nested { bool n(other::P a, other::P b) const { return a == b; } };
    bool lam(other::P a, other::P b) const { return [&] { return a == b; }(); }
    template <class T> bool tm(T a, T b) const { return a == b; }
};
bool Box::ool(other::P a, other::P b) const { return a == b; }
template <class T> bool free_tm(T a, T b) { return a == b; }
bool use_member = Box{}.tm(other::P{}, other::P{});
bool use_free = free_tm(other::P{}, other::P{});
}
";
    with_unit("wp191_phase2_using_directive_m8", src, |u| {
        let ns_ops = find_ns(u, "ops");
        let ns_other = find_ns(u, "other");
        let rec_p = find_decl(u, DeclKind::CXXRecord, "P");

        assert!(
            check_walk_agrees_with_kiln(u).is_empty(),
            "walk mismatches: {:?}",
            check_walk_agrees_with_kiln(u)
        );

        let walked = operator_exprs(u);
        let phase2_eqs: Vec<_> = walked
            .iter()
            .filter(|o| o.spec.is_some() && span_text(u, src, o.op_range) == "==")
            .collect();
        assert_eq!(
            phase2_eqs.len(),
            2,
            "expected 2 Phase 2 `==` ops (`Box::tm` and `free_tm`), got: {phase2_eqs:#?}"
        );
        for op in &phase2_eqs {
            match op.callee {
                OperatorCallee::Function { how, udir_path, found_in, .. } => {
                    assert_eq!(how, Lookup::Unqualified);
                    assert_eq!(found_in, FoundScope::Namespace(ns_ops));
                    let udir = *udir_path
                        .directives(u.ast())
                        .last()
                        .expect("Phase 2 `SpecRef` must preserve the directive path (kills M8)");
                    assert_eq!(
                        u.ast().using_target(udir).map(|t| u.ast().primary_context(t)),
                        Some(ns_ops),
                        "using_directive must target `legacy::ops`"
                    );
                }
                other => panic!("expected Function with udir, got {other:?}"),
            }
            let assoc = op.assoc.as_known().expect("known assoc for P == P");
            assert!(assoc.namespaces.contains(&ns_other));
            assert!(assoc.classes.contains(&rec_p));
        }

        // Phase 1 `==` ops (`inl`, `ool`, `Nested::n`, `lam`) all report udir too.
        let phase1_eqs: Vec<_> = walked
            .iter()
            .filter(|o| {
                o.spec.is_none()
                    && span_text(u, src, o.op_range) == "=="
                    && matches!(o.callee, OperatorCallee::Function { .. })
            })
            .collect();
        assert_eq!(phase1_eqs.len(), 4);
        for op in phase1_eqs {
            let OperatorCallee::Function { udir_path, .. } = op.callee else {
                unreachable!();
            };
            let udir = *udir_path.directives(u.ast()).last().expect("Phase 1 `==` must carry udir");
            assert_eq!(
                u.ast().using_target(udir).map(|t| u.ast().primary_context(t)),
                Some(ns_ops)
            );
        }
    });
}

#[test]
fn wp191_fr1_folds_fail_closed_direct_and_macro() {
    // WP-191 MF1 & MF2 + adversarial variants:
    // - Unary right fold `(x + ...)` and unary left fold `(... + x)`
    // - Binary right fold `(x + ... + init)` and binary left fold `(init + ... + x)`
    // - Both class operators (`lib::A`) and built-in enum operators (`app::U`)
    // - 1-element unary fold (`t_ur(lib::A{})`)
    // - Every fold shape BOTH direct AND through a macro
    //
    // In EVERY case:
    // - MUST NOT panic in debug builds (MF1).
    // - MUST NEVER synthesize a walk-only `Builtin` or `Known` fact for fold
    //   inner combinations without a Kiln row (MF2): every Phase 2 fold entry
    //   fails closed with `OperatorCallee::Unknown(...)` and
    //   `AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)`.
    let src = r"
namespace lib {
struct A { int v; };
A operator+(A x, A y) { return {x.v + y.v}; }
}
namespace app {
enum U { u1 = 1, u2 = 2 };
#define UNARY_R(x) ((x) + ...)
#define UNARY_L(x) (... + (x))
#define BINARY_R(x, init) ((x) + ... + (init))
#define BINARY_L(init, x) ((init) + ... + (x))

template <class... T> auto f_ur(T... x) { return (x + ...); }
template <class... T> auto f_ul(T... x) { return (... + x); }
template <class I, class... T> auto f_br(I init, T... x) { return (x + ... + init); }
template <class I, class... T> auto f_bl(I init, T... x) { return (init + ... + x); }

template <class... T> auto m_ur(T... x) { return UNARY_R(x); }
template <class... T> auto m_ul(T... x) { return UNARY_L(x); }
template <class I, class... T> auto m_br(I init, T... x) { return BINARY_R(x, init); }
template <class I, class... T> auto m_bl(I init, T... x) { return BINARY_L(init, x); }

// Class operator instantiations (direct + macro + 1-element).
lib::A c_ur = f_ur(lib::A{1}, lib::A{2}, lib::A{3});
lib::A c_ul = f_ul(lib::A{1}, lib::A{2}, lib::A{3});
lib::A c_br = f_br(lib::A{0}, lib::A{1}, lib::A{2});
lib::A c_bl = f_bl(lib::A{0}, lib::A{1}, lib::A{2});
lib::A c_one = f_ur(lib::A{7});

lib::A mc_ur = m_ur(lib::A{1}, lib::A{2}, lib::A{3});
lib::A mc_ul = m_ul(lib::A{1}, lib::A{2}, lib::A{3});
lib::A mc_br = m_br(lib::A{0}, lib::A{1}, lib::A{2});
lib::A mc_bl = m_bl(lib::A{0}, lib::A{1}, lib::A{2});

// Built-in enum operator instantiations (direct + macro).
int e_ur = f_ur(u1, u2, u1);
int e_ul = f_ul(u1, u2, u1);
int e_br = f_br(u1, u2, u1);
int e_bl = f_bl(u1, u2, u1);

int me_ur = m_ur(u1, u2, u1);
int me_ul = m_ul(u1, u2, u1);
int me_br = m_br(u1, u2, u1);
int me_bl = m_bl(u1, u2, u1);
}
";
    with_unit("wp191_fr1_folds_fail_closed_direct_and_macro", src, |u| {
        let walked = operator_exprs(u);
        let pattern_folds: Vec<_> =
            walked.iter().filter(|o| o.spec.is_none() && o.kind == OperatorKind::Fold).collect();
        assert_eq!(
            pattern_folds.len(),
            8,
            "expected 8 dependent fold patterns (4 direct + 4 macro)"
        );

        let inst_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_some()).collect();
        assert!(
            !inst_ops.is_empty(),
            "expected Phase 2 fail-closed entries for instantiated folds"
        );
        // Every single Phase 2 fold entry MUST fail closed (never Builtin,
        // never Function, never Known assoc).
        let mut no_row_count = 0usize;
        let mut unwalked_spec_count = 0usize;
        for op in &inst_ops {
            match op.callee {
                OperatorCallee::Unknown(cause) if cause == CAUSE_NO_KILN_ROW => no_row_count += 1,
                OperatorCallee::Unknown(cause) if cause == CAUSE_UNWALKED_SPEC_ROW => {
                    unwalked_spec_count += 1;
                }
                other => panic!(
                    "fold instantiation must fail closed with Unknown, NEVER {other:?} (op={op:#?})"
                ),
            }
            assert_eq!(
                op.assoc,
                AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement),
                "fold instantiation must NOT synthesize Known assoc (MF2): {op:#?}"
            );
        }
        // 16 multi-element instantiations (8 class + 8 enum) each have 2 inner
        // combinations at `...` -> 32 `CAUSE_NO_KILN_ROW` entries.
        assert_eq!(
            no_row_count, 32,
            "expected 32 inner-combination Unknown(no-kiln-row) entries across 16 folds"
        );
        // And every unmatched `+` SpecRef across those 16 folds fails closed
        // with `CAUSE_UNWALKED_SPEC_ROW` (binary folds have 2 `+` tokens!).
        assert!(
            unwalked_spec_count >= 16,
            "expected unmatched `+` SpecRef entries to fail closed, got {unwalked_spec_count}"
        );
    });
}

#[test]
fn wp191_fr1_nsdmi_nested_class_templates_direct_and_macro() {
    // WP-191 MF1 shape (b) + adversarial variant: NSDMIs in class templates
    // and nested class templates, both direct and through a macro.
    let src = r"
namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
}
#define NSDMI_EQ(x, y) ((x) == (y))
template <class T>
struct Outer {
    T oa{};
    bool oc = (oa == oa);
    bool om = NSDMI_EQ(oa, oa);
    template <class U>
    struct Inner {
        T a{};
        U b{};
        bool c = (a == b);
        bool m = NSDMI_EQ(a, b);
    };
};
Outer<lib::A> o1;
Outer<lib::A>::Inner<lib::A> i1;
";
    with_unit("wp191_fr1_nsdmi_nested_class_templates_direct_and_macro", src, |u| {
        let ns_lib = find_ns(u, "lib");
        let rec_a = find_decl(u, DeclKind::CXXRecord, "A");

        assert!(
            check_walk_agrees_with_kiln(u).is_empty(),
            "walk mismatches: {:?}",
            check_walk_agrees_with_kiln(u)
        );

        let walked = operator_exprs(u);
        let inst_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_some()).collect();
        assert_eq!(
            inst_ops.len(),
            4,
            "expected 4 instantiated NSDMI `==` ops (Outer direct+macro, Inner direct+macro), got: {inst_ops:#?}"
        );
        for op in &inst_ops {
            let spec_decl = op.spec.unwrap();
            assert_eq!(
                u.ast().decls.get(spec_decl).kind(),
                DeclKind::Field,
                "NSDMI SpecRef is keyed on Field"
            );
            assert!(matches!(op.callee, OperatorCallee::Function { how: Lookup::Adl, .. }));
            let assoc = op.assoc.as_known().expect("known assoc for NSDMI A == A");
            assert!(assoc.namespaces.contains(&ns_lib));
            assert!(assoc.classes.contains(&rec_a));
        }
    });
}

#[test]
fn wp191_fr1_default_args_in_templates_direct_and_macro() {
    // Adversarial variant: default arguments in free & member templates, both
    // direct and through a macro.
    let src = r"
namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
}
#define DARG_EQ(T) (T{} == T{})
template <class T>
bool fn_darg(T a, bool b = (T{} == T{}), bool m = DARG_EQ(T)) {
    return b && m;
}
template <class T>
struct Box {
    bool mem_darg(T a, bool b = (T{} == T{}), bool m = DARG_EQ(T)) const {
        return b && m;
    }
};
bool r1 = fn_darg(lib::A{});
bool r2 = Box<lib::A>{}.mem_darg(lib::A{});
";
    with_unit("wp191_fr1_default_args_in_templates_direct_and_macro", src, |u| {
        let ns_lib = find_ns(u, "lib");
        let rec_a = find_decl(u, DeclKind::CXXRecord, "A");

        assert!(
            check_walk_agrees_with_kiln(u).is_empty(),
            "walk mismatches: {:?}",
            check_walk_agrees_with_kiln(u)
        );

        let walked = operator_exprs(u);
        let inst_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_some()).collect();
        assert_eq!(
            inst_ops.len(),
            4,
            "expected 4 instantiated default-arg `==` ops (fn + mem, direct + macro), got: {inst_ops:#?}"
        );
        for op in &inst_ops {
            assert!(matches!(op.callee, OperatorCallee::Function { how: Lookup::Adl, .. }));
            let assoc = op.assoc.as_known().expect("known assoc");
            assert!(assoc.namespaces.contains(&ns_lib));
            assert!(assoc.classes.contains(&rec_a));
        }
    });
}

#[test]
fn wp191_fr1_lambdas_in_templates_direct_and_macro() {
    // WP-191 MF1 shape (c) + adversarial variant: lambdas in function
    // templates and member templates, both direct and through a macro.
    let src = r"
namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
}
#define LAM_EQ(x, y) ([&] { return (x) == (y); }())
template <class T>
bool fn_lam(T a) {
    bool d = [&] { return a == a; }();
    bool m = LAM_EQ(a, a);
    return d && m;
}
template <class T>
struct Outer {
    template <class U>
    bool mem_lam(T t, U u) const {
        bool d = [&] { return t == u; }();
        bool m = LAM_EQ(t, u);
        return d && m;
    }
};
bool r1 = fn_lam(lib::A{});
bool r2 = Outer<lib::A>{}.mem_lam(lib::A{}, lib::A{});
";
    with_unit("wp191_fr1_lambdas_in_templates_direct_and_macro", src, |u| {
        let ns_lib = find_ns(u, "lib");
        let rec_a = find_decl(u, DeclKind::CXXRecord, "A");

        assert!(
            check_walk_agrees_with_kiln(u).is_empty(),
            "walk mismatches: {:?}",
            check_walk_agrees_with_kiln(u)
        );

        let walked = operator_exprs(u);
        let inst_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_some()).collect();
        let eq_ops: Vec<_> = inst_ops.iter().filter(|o| o.kind == OperatorKind::Binary).collect();
        let call_ops: Vec<_> = inst_ops.iter().filter(|o| o.kind == OperatorKind::Call).collect();
        assert_eq!(
            eq_ops.len(),
            4,
            "expected 4 instantiated `==` inside lambdas, got: {eq_ops:#?}"
        );
        assert_eq!(
            call_ops.len(),
            4,
            "expected 4 instantiated lambda `()` calls, got: {call_ops:#?}"
        );
        for op in &eq_ops {
            assert!(matches!(op.callee, OperatorCallee::Function { how: Lookup::Adl, .. }));
            let assoc = op.assoc.as_known().expect("known assoc");
            assert!(assoc.namespaces.contains(&ns_lib));
            assert!(assoc.classes.contains(&rec_a));
        }
        for op in &call_ops {
            assert!(matches!(op.callee, OperatorCallee::Function { how: Lookup::Member, .. }));
        }
    });
}

#[test]
fn wp191_fr1_generic_lambdas_two_types_direct_and_macro() {
    // WP-191 MF3 + adversarial variant: generic lambdas called twice with
    // different types (class ADL operator AND built-in enum operator), both
    // direct and through a macro, and also nested inside a member template.
    let src = r"
namespace lib {
struct A { int v; };
A operator+(A x, A y) { return {x.v + y.v}; }
enum E { e1 = 1, e2 = 2 };
}
#define MAKE_GLAM() ([](auto x, auto y) { return x + y; })
#define CALL_GLAM(g, x, y) ((g)((x), (y)))

auto g_direct = [](auto x, auto y) { return x + y; };
auto g_macro = MAKE_GLAM();

lib::A a1 = g_direct(lib::A{1}, lib::A{2});
int e1 = g_direct(lib::e1, lib::e2);

lib::A a2 = CALL_GLAM(g_macro, lib::A{3}, lib::A{4});
int e2 = CALL_GLAM(g_macro, lib::e1, lib::e2);

template <class T>
struct Holder {
    template <class U>
    auto run(T t, U u) const {
        auto inner = [](auto p, auto q) { return p + q; };
        return inner(t, u);
    }
};
lib::A a3 = Holder<lib::A>{}.run(lib::A{5}, lib::A{6});
int e3 = Holder<lib::E>{}.run(lib::e1, lib::e2);
";
    with_unit("wp191_fr1_generic_lambdas_two_types_direct_and_macro", src, |u| {
        let ns_lib = find_ns(u, "lib");
        let rec_a = find_decl(u, DeclKind::CXXRecord, "A");
        let enum_e = find_decl(u, DeclKind::Enum, "E");

        assert!(
            check_walk_agrees_with_kiln(u).is_empty(),
            "walk mismatches: {:?}",
            check_walk_agrees_with_kiln(u)
        );

        let walked = operator_exprs(u);
        let inst_plus: Vec<_> = walked
            .iter()
            .filter(|o| {
                o.spec.is_some()
                    && o.kind == OperatorKind::Binary
                    && o.callee != OperatorCallee::Dependent
            })
            .collect();
        // 3 generic lambdas (g_direct, g_macro, Holder::run's inner) x 2 types
        // (lib::A, lib::E) = 6 resolved instantiated `+` operations.
        assert_eq!(
            inst_plus.len(),
            6,
            "expected 6 generic-lambda instantiated `+` ops (3 lambdas x 2 types), got: {inst_plus:#?}"
        );
        // Plus the 2 still-dependent patterns of `Holder::run`'s inner generic
        // lambda instantiated inside `Holder<lib::A>::run` and `Holder<lib::E>::run`.
        let nested_dep_plus = walked
            .iter()
            .filter(|o| {
                o.spec.is_some()
                    && o.kind == OperatorKind::Binary
                    && o.callee == OperatorCallee::Dependent
            })
            .count();
        assert_eq!(nested_dep_plus, 2);
        let fn_plus: Vec<_> = inst_plus
            .iter()
            .filter(|o| matches!(o.callee, OperatorCallee::Function { how: Lookup::Adl, .. }))
            .collect();
        let bi_plus: Vec<_> =
            inst_plus.iter().filter(|o| o.callee == OperatorCallee::Builtin).collect();
        assert_eq!(fn_plus.len(), 3, "3 lib::A instantiations resolve via ADL");
        assert_eq!(bi_plus.len(), 3, "3 lib::E instantiations resolve to Builtin");
        for op in fn_plus {
            let assoc = op.assoc.as_known().expect("known assoc for A + A");
            assert!(assoc.namespaces.contains(&ns_lib));
            assert!(assoc.classes.contains(&rec_a));
        }
        for op in bi_plus {
            let assoc = op.assoc.as_known().expect("known assoc for E + E");
            assert!(assoc.namespaces.contains(&ns_lib));
            assert!(assoc.enums.contains(&enum_e));
        }
    });
}

#[test]
fn wp191_fr1_variable_templates_direct_and_macro() {
    // Adversarial variant: variable templates (class ADL & enum built-in) and
    // static data member templates, both direct and through a macro.
    let src = r"
namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
enum E { e1 = 1 };
}
#define VT_EQ(T) (T{} == T{})
template <class T> bool vt_direct = (T{} == T{});
template <class T> bool vt_macro = VT_EQ(T);
template <class T> struct Box {
    static inline bool sdm_direct = (T{} == T{});
    static inline bool sdm_macro = VT_EQ(T);
};
bool b1 = vt_direct<lib::A>;
bool b2 = vt_direct<lib::E>;
bool b3 = vt_macro<lib::A>;
bool b4 = vt_macro<lib::E>;
bool b5 = Box<lib::A>::sdm_direct;
bool b6 = Box<lib::A>::sdm_macro;
";
    with_unit("wp191_fr1_variable_templates_direct_and_macro", src, |u| {
        assert!(
            check_walk_agrees_with_kiln(u).is_empty(),
            "walk mismatches: {:?}",
            check_walk_agrees_with_kiln(u)
        );
        let walked = operator_exprs(u);
        let inst_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_some()).collect();
        assert_eq!(
            inst_ops.len(),
            6,
            "expected 6 instantiated variable-template/SDM `==` ops, got: {inst_ops:#?}"
        );
        assert_eq!(
            inst_ops
                .iter()
                .filter(|o| matches!(o.callee, OperatorCallee::Function { how: Lookup::Adl, .. }))
                .count(),
            4
        );
        assert_eq!(inst_ops.iter().filter(|o| o.callee == OperatorCallee::Builtin).count(), 2);
    });
}

#[test]
fn wp191_fr1_requires_clauses_direct_and_macro() {
    // Adversarial variant + SF4: `requires`-clauses and `concept` satisfaction
    // checks, both direct and through a macro. Kiln records `SpecRef` rows for
    // constraint satisfaction checks without creating a walked specialization
    // AST body; SF4 MUST fail closed (`CAUSE_UNWALKED_SPEC_ROW`), never
    // silently drop them, and MUST NOT panic.
    let src = r"
namespace lib {
struct A { int v; };
constexpr bool operator==(A, A) { return true; }
}
#define REQ_EQ(T) (T{} == T{})
template <class T>
concept HasEqDirect = requires(T a, T b) { a == b; };
template <class T>
concept HasEqMacro = requires(T a) { REQ_EQ(T); };

template <class T>
    requires (T{} == T{})
int req_direct(T) { return 1; }

template <class T>
    requires REQ_EQ(T)
int req_macro(T) { return 2; }

static_assert(HasEqDirect<lib::A>);
static_assert(HasEqMacro<lib::A>);
int r1 = req_direct(lib::A{});
int r2 = req_macro(lib::A{});
";
    with_unit("wp191_fr1_requires_clauses_direct_and_macro", src, |u| {
        let walked = operator_exprs(u);
        // Pattern dependent `==` expressions in concepts and requires-clauses
        // are walked in Phase 1.
        let pattern_ops: Vec<_> = walked
            .iter()
            .filter(|o| o.spec.is_none() && o.callee == OperatorCallee::Dependent)
            .collect();
        assert_eq!(
            pattern_ops.len(),
            4,
            "expected 4 dependent pattern `==` ops (2 concepts + 2 requires-clauses), got: {pattern_ops:#?}"
        );

        // Every instantiated constraint satisfaction check's `SpecRef` is caught
        // fail-closed by SF4 (`CAUSE_UNWALKED_SPEC_ROW`), never silently dropped!
        let unwalked: Vec<_> = walked
            .iter()
            .filter(|o| {
                o.spec.is_some() && o.callee == OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW)
            })
            .collect();
        assert!(
            unwalked.len() >= 4,
            "expected >=4 SF4 fail-closed entries for concept/requires checks (kills SF4 mutant), got: {unwalked:#?}"
        );
        for op in unwalked {
            assert_eq!(op.expr, None);
            assert_eq!(op.assoc, AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement));
        }
    });
}

#[test]
fn wp191_fr1_decltype_in_instantiations_direct_and_macro() {
    // Adversarial variant: `decltype` in instantiations (trailing return type,
    // local alias inside template body, and alias template), both direct and
    // through a macro. No panics; every SpecRef is either matched accurately or
    // caught fail-closed by SF4.
    let src = r"
namespace lib {
struct A { int v; };
A operator+(A x, A y) { return {x.v + y.v}; }
}
#define DT_ADD(x, y) decltype((x) + (y))

template <class T>
auto dt_ret_direct(T a) -> decltype(a + a) {
    using R = decltype(a + a);
    return R{a.v};
}
template <class T>
auto dt_ret_macro(T a) -> DT_ADD(a, a) {
    using R = DT_ADD(a, a);
    return R{a.v};
}
template <class T>
using DtAliasDirect = decltype(T{} + T{});
template <class T>
using DtAliasMacro = DT_ADD(T{}, T{});

lib::A r1 = dt_ret_direct(lib::A{1});
lib::A r2 = dt_ret_macro(lib::A{2});
DtAliasDirect<lib::A> r3{3};
DtAliasMacro<lib::A> r4{4};
";
    with_unit("wp191_fr1_decltype_in_instantiations_direct_and_macro", src, |u| {
        let ns_lib = find_ns(u, "lib");
        let rec_a = find_decl(u, DeclKind::CXXRecord, "A");
        let walked = operator_exprs(u);

        let inst_ops: Vec<_> = walked.iter().filter(|o| o.spec.is_some()).collect();
        assert!(!inst_ops.is_empty(), "expected Phase 2 entries for decltype instantiations");
        // Every Kiln `SpecRef` operator row in this TU must be accounted for
        // either as a matched `Function` (for walked trailing return / local
        // alias `decltype`) or as `Unknown(CAUSE_UNWALKED_SPEC_ROW)` (for alias
        // templates which have no specialization AST decl).
        let mut fn_count = 0usize;
        let mut unwalked_count = 0usize;
        for op in &inst_ops {
            match op.callee {
                OperatorCallee::Function { how: Lookup::Adl, .. } => {
                    fn_count += 1;
                    let assoc = op.assoc.as_known().expect("known assoc for A + A");
                    assert!(assoc.namespaces.contains(&ns_lib));
                    assert!(assoc.classes.contains(&rec_a));
                }
                OperatorCallee::Unknown(cause) if cause == CAUSE_UNWALKED_SPEC_ROW => {
                    unwalked_count += 1;
                    assert_eq!(
                        op.assoc,
                        AssocSetResult::Unknown(AssocUnknown::KilnWalkDisagreement)
                    );
                }
                other => panic!("unexpected callee in decltype instantiation: {other:?}"),
            }
        }
        assert!(fn_count >= 2, "expected walked decltype Function ops, got {fn_count}");
        assert!(
            unwalked_count >= 2,
            "expected alias-template decltype SpecRefs caught fail-closed by SF4, got {unwalked_count}"
        );
    });
}

#[test]
fn wp191_fr1_reviewer_probes_all_shapes() {
    // All 12 non-fold shapes from `origin/review-probes/wp191:probes/zz_191.rs`
    // in one translation unit: NSDMI, lambda in function template, generic
    // lambda, static data member, variable template, default argument, member
    // template, local class in template, rewritten `!=`, explicit
    // instantiation, built-in enum instantiation, and constructor initializer.
    // Zero panics, zero `Unknown`s, and full `SpecRef` agreement!
    let src = r"
namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> struct W { T a{}; bool c = (a == a); };
W<lib::A> w1;
template <class T> bool lam(T a) { return [&] { return a == a; }(); }
bool l1 = lam(lib::A{});
auto g = [](auto x) { return x == x; };
bool g1 = g(lib::A{});
template <class T> struct V { static inline bool b = T{} == T{}; };
bool v1 = V<lib::A>::b;
template <class T> bool vt = T{} == T{};
bool vt1 = vt<lib::A>;
template <class T> bool d(T a, bool b = T{} == T{}) { return b; }
bool d1 = d(lib::A{});
template <class T> struct O { template <class U> bool m(T t, U u) { return t == u; } };
bool o1 = O<lib::A>{}.m(lib::A{}, lib::A{});
template <class T> bool lc(T t) { struct L { static bool k(T a) { return a == a; } }; return L::k(t); }
bool lc1 = lc(lib::A{});
template <class T> bool rw(T a, T b) { return a != b; }
bool rw1 = rw(lib::A{}, lib::A{});
template <class T> bool ei(T a) { return a == a; }
template bool ei<lib::A>(lib::A);
template <class T> bool en(T a) { return a == a; }
bool en1 = en(lib::e1);
template <class T> struct CI { bool c; CI(T a) : c(a == a) {} };
CI<lib::A> ci1{lib::A{}};
";
    with_unit("wp191_fr1_reviewer_probes_all_shapes", src, |u| {
        let mismatches = check_walk_agrees_with_kiln(u);
        assert!(
            mismatches.is_empty(),
            "all 12 reviewer shapes must agree with Kiln (including SpecRefs), got: {mismatches:#?}"
        );
    });
}

// ===========================================================================
// WP-191 fix round 2 (MF-A, MF-B): no walk-only `Known` set where non-member
// ADL ran; the walk computes sets on the unconverted operands. Every source is
// checked with `clang++-19 -std=c++20 -fsyntax-only` (its `static_assert`s
// pass in Kiln too) and with an added namespace-scope operator that changes
// the result type (`.build/impl-191-fr2/clang/`).
// ===========================================================================

/// Walked entries whose operator token text is `tok`, in Phase 1 (`spec ==
/// None`) or Phase 2.
fn walked_phase(u: &Unit<'_>, src: &str, tok: &str, phase2: bool) -> Vec<OperatorExpr> {
    walked_with_text(u, src, tok).into_iter().filter(|o| o.spec.is_some() == phase2).collect()
}

fn known_has(o: &OperatorExpr, ns: DeclId, cls: DeclId) -> bool {
    o.assoc.as_known().is_some_and(|a| a.namespaces.contains(&ns) && a.classes.contains(&cls))
}

const FR2_SAME: &str = "template <class T, class U> constexpr bool same = false;\n\
                        template <class T> constexpr bool same<T, T> = true;\n";

/// W1 and its variants: a non-member `operator==` whose parameters are a base
/// `B` by value (V1), `const B` by value (V2), `B&&` (V3), and a converting
/// constructor `B(n1::D1)` that is not a base conversion (V4). Clang: adding
/// `n1::operator==(const D1&, const D1&)` changes the result to `int`, so `n1`
/// and `D1` are associated in every case and phase.
#[test]
fn wp191_fr2_mfb_by_value_operands_unconverted_w1() {
    let body = r"
struct B { int v; };
namespace n1 { struct D1 : B {}; }
#if V == 1
bool operator==(B, B) { return true; }
#elif V == 2
bool operator==(const B, const B) { return true; }
#elif V == 3
bool operator==(B&&, B&&) { return true; }
#endif
#if V == 3
template <class T> auto pe(T) { return T{} == T{}; }
auto r2 = n1::D1{} == n1::D1{};
#else
template <class T> auto pe(T x) { return x == x; }
n1::D1 d;
auto r2 = d == d;
#endif
auto r1 = pe(n1::D1{});
static_assert(same<decltype(r1), bool> && same<decltype(r2), bool>);
";
    let conv = r"
namespace n1 { struct D1 {}; }
struct B { B(n1::D1) {} };
bool operator==(B, B) { return true; }
template <class T> auto pe(T x) { return x == x; }
auto r1 = pe(n1::D1{});
n1::D1 d;
auto r2 = d == d;
static_assert(same<decltype(r1), bool> && same<decltype(r2), bool>);
";
    for (v, text) in [(1, body), (2, body), (3, body), (4, conv)] {
        let src = format!("#define V {v}\n{FR2_SAME}{text}");
        with_unit(&format!("wp191_fr2_mfb_w1_v{v}"), &src, |u| {
            let n1 = find_ns(u, "n1");
            let d1 = find_decl(u, DeclKind::CXXRecord, "D1");
            // Phase 1: Kiln's main row is computed on the unconverted
            // operands; with MF-B the walk is too, so they agree on a set
            // holding `n1` and `D1`.
            let p1 = walked_phase(u, &src, "==", false);
            let p1: Vec<_> =
                p1.iter().filter(|o| matches!(o.callee, OperatorCallee::Function { .. })).collect();
            assert_eq!(p1.len(), 1, "V{v}: one resolved Phase 1 `==`: {p1:#?}");
            assert!(known_has(p1[0], n1, d1), "V{v} Phase 1: {:#?}", p1[0]);
            // Phase 2 (`pe<n1::D1>`): until the pin `76435783a` Kiln K1
            // computed the SpecRef set on the converted (copied) operands for
            // V1, V2 and V4 (`{::}`, `{B}`), which disagreed with the walk
            // (`KilnWalkDisagreement`, fail closed); V3 (`B&&`, no copy)
            // agreed. Kiln WP-3789 computes it on the unconverted operands,
            // so every variant is `Known` with `n1` and `D1` (WP-218).
            let p2 = walked_phase(u, &src, "==", true);
            assert_eq!(p2.len(), 1, "V{v}: one Phase 2 `==`: {p2:#?}");
            assert!(matches!(p2[0].callee, OperatorCallee::Function { .. }));
            assert!(known_has(&p2[0], n1, d1), "V{v} Phase 2: {:#?}", p2[0]);
        });
    }
}

/// W2 and its variants: member operators taking a base `B` by value, with
/// `==`, `<`, `+`, `<=>` and a rewritten `>` through the member `<=>`. Clang:
/// adding `n1::operator@(const B&, const n1::D1&)` changes every result type,
/// so non-member ADL ran. Kiln's member rows carried no set until the pin
/// `76435783a` (§18.13.7, K3), so every member entry was `Unknown(NoKilnSet)`
/// in both phases; Kiln WP-3791 records the non-member set on them, and
/// every member entry is `Known` with `n1` and `D1` (WP-218).
#[test]
fn wp191_fr2_mfa_member_operators_by_value_w2() {
    let src = format!(
        "{FR2_SAME}{}",
        r"
namespace o { struct Ord { int c; }; bool operator>(Ord, int) { return true; } }
struct B { int v;
  bool operator==(B) const { return true; }
  bool operator<(B) const { return true; }
  B operator+(B) const { return *this; }
  o::Ord operator<=>(B) const { return {0}; }
  B& operator+=(B) { return *this; }
  B& operator<<=(B) { return *this; } };
namespace n1 { struct D1 : B {}; }
B b; n1::D1 d;
auto e1 = b == d; auto l1 = b < d; auto p1 = b + d; auto s1 = b <=> d; auto g1 = b > d;
B c1 = (b += d); B h1 = (b <<= d);
template <class T> B pc(B x, T y) { return x += y; }
template <class T> B ph(B x, T y) { return x <<= y; }
B c2 = pc(b, d); B h2 = ph(b, d);
template <class T> auto pe(B x, T y) { return x == y; }
template <class T> auto pl(B x, T y) { return x < y; }
template <class T> auto pp(B x, T y) { return x + y; }
template <class T> auto ps(B x, T y) { return x <=> y; }
template <class T> auto pg(B x, T y) { return x > y; }
auto e2 = pe(b, d); auto l2 = pl(b, d); auto p2 = pp(b, d); auto s2 = ps(b, d); auto g2 = pg(b, d);
static_assert(same<decltype(e1), bool> && same<decltype(e2), bool>);
static_assert(same<decltype(s1), o::Ord> && same<decltype(g2), bool>);
"
    );
    with_unit("wp191_fr2_mfa_member_operators_by_value_w2", &src, |u| {
        let o_ns = find_ns(u, "o");
        let n1 = find_ns(u, "n1");
        let d1 = find_decl(u, DeclKind::CXXRecord, "D1");
        for phase2 in [false, true] {
            // Fix round 3 SF-a: a member compound assignment is not
            // member-only (clang `q2_compound.cpp`: non-member ADL runs).
            for tok in ["==", "<", "+", "<=>", ">", "+=", "<<="] {
                let ops: Vec<_> = walked_phase(u, &src, tok, phase2)
                    .into_iter()
                    .filter(|o| !matches!(o.callee, OperatorCallee::Dependent))
                    .collect();
                assert!(!ops.is_empty(), "`{tok}` phase2={phase2}");
                for op in &ops {
                    match op.callee {
                        OperatorCallee::Function { how: Lookup::Member, .. } => assert!(
                            known_has(op, n1, d1),
                            "member `{tok}` phase2={phase2}: {op:#?}"
                        ),
                        // `b > d`'s secondary `o::operator>(Ord, int)`: Kiln's
                        // non-member row carries the set.
                        OperatorCallee::Function { .. } => {
                            assert!(
                                op.assoc.as_known().is_some_and(|a| a.namespaces.contains(&o_ns))
                            );
                        }
                        ref other => panic!("`{tok}` phase2={phase2}: {other:?}"),
                    }
                }
            }
        }
    });
}

/// W3 and its variants: `co_await` through the promise's `await_transform`
/// (`d::Aw` -> `x::X`). V1: `x::X` is its own awaiter; V2: a non-member
/// `x::operator co_await(X)`; V3: a member `X::operator co_await()`. Clang:
/// adding `x::operator co_await(X&&)` changes V1's result and makes V2 and V3
/// ambiguous, while `d::operator co_await(Aw)` changes nothing: `{x, X}` is
/// associated, `d` is not.
#[test]
fn wp191_fr2_mfab_coawait_await_transform_w3() {
    let body = r"
namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void*) noexcept { return {}; }
  void* address() const noexcept { return nullptr; }
};
}
struct sa { bool await_ready() noexcept { return true; } template <class H> void await_suspend(H) noexcept {} void await_resume() noexcept {} };
struct Mid { bool await_ready() { return true; } template <class H> void await_suspend(H) {} short await_resume() { return 1; } };
namespace x { struct X { bool await_ready() { return true; } template <class H> void await_suspend(H) {} int await_resume() { return 1; }
#if V == 3
  Mid operator co_await() { return {}; }
#endif
}; }
#if V == 2
namespace x { Mid operator co_await(X) { return {}; } }
#endif
namespace d { struct Aw {}; }
struct task { struct promise_type { task get_return_object() { return {}; } sa initial_suspend() noexcept { return {}; } sa final_suspend() noexcept { return {}; } void return_void() {} void unhandled_exception() {}
  x::X await_transform(d::Aw) { return {}; } }; };
#if V == 1
#define WANT int
#else
#define WANT short
#endif
task co() { auto r = co_await d::Aw{}; static_assert(same<decltype(r), WANT>); (void)r; }
template <class T> task cot(T t) { auto r = co_await t; static_assert(same<decltype(r), WANT>); (void)r; }
task x2 = cot(d::Aw{});
";
    for v in 1..=3 {
        let src = format!("#define V {v}\n{FR2_SAME}{body}");
        with_unit(&format!("wp191_fr2_mfab_coawait_v{v}"), &src, |u| {
            let x_ns = find_ns(u, "x");
            let x_rec = find_decl(u, DeclKind::CXXRecord, "X");
            for phase2 in [false, true] {
                let ops: Vec<_> = walked_phase(u, &src, "co_await", phase2)
                    .into_iter()
                    .filter(|o| !matches!(o.callee, OperatorCallee::Dependent))
                    .collect();
                assert_eq!(ops.len(), 1, "V{v} phase2={phase2}: {ops:#?}");
                let op = &ops[0];
                match v {
                    // No `operator co_await`: until the pin `76435783a` Phase 1
                    // had no Kiln entry (§18.13.6) and Phase 2 a `SPEC_BUILTIN`
                    // row with no set (Kiln K2), so no set. Kiln WP-3790
                    // records the set of the `await_transform` result on both
                    // (WP-218): `{x}`, `{X}`, not `d`.
                    1 => {
                        assert_eq!(op.callee, OperatorCallee::Builtin, "V1 phase2={phase2}");
                        assert!(known_has(op, x_ns, x_rec), "V1 phase2={phase2}: {op:#?}");
                        let d_ns = find_ns(u, "d");
                        assert!(!op.assoc.as_known().unwrap().namespaces.contains(&d_ns));
                    }
                    // Non-member `x::operator co_await`: Kiln's row holds the
                    // set of the `await_transform` result, and the walk (MF-B)
                    // agrees: `{x}`, `{X}`, not `d`.
                    2 => {
                        assert!(matches!(
                            op.callee,
                            OperatorCallee::Function { how: Lookup::Adl, .. }
                        ));
                        assert!(known_has(op, x_ns, x_rec), "V2 phase2={phase2}: {op:#?}");
                        let d_ns = find_ns(u, "d");
                        assert!(!op.assoc.as_known().unwrap().namespaces.contains(&d_ns));
                    }
                    // Member `X::operator co_await`: ADL ran; no Kiln set until
                    // the pin `76435783a` (K3), the non-member set from Kiln
                    // WP-3791 (WP-218).
                    _ => {
                        assert!(matches!(
                            op.callee,
                            OperatorCallee::Function { how: Lookup::Member, .. }
                        ));
                        assert!(known_has(op, x_ns, x_rec), "V3 phase2={phase2}: {op:#?}");
                    }
                }
            }
        });
    }
}
/// The member-only operators `=`, `[]`, `()` (including a surrogate call) and
/// `->` on a class operand, in both phases: no non-member candidates exist
/// (clang rejects a namespace-scope `operator=`, `[]`, `()` or `->`), so no
/// ADL runs, and the walk's set stays `Known` where a Kiln row backs the
/// entry: a member row (`how=member`, no set) or a `REF_BUILTIN` /
/// `SPEC_BUILTIN` row for the built-in `cp[0]`. `i = ci` (an `int` left
/// operand, clang's DR507 path) is a §18.13.1 no-row form in both phases.
#[test]
fn wp191_fr2_mfa_member_only_operators_stay_known() {
    let src = r"
namespace n { struct S { int v; S& operator=(const S&) = default; int operator[](int) const { return 1; } int operator()(int) const { return 2; } S* operator->() { return this; } };
  struct CP { operator const int*() const { return nullptr; } };
  int fn(int x) { return x; }
  struct Sur { using F = int (*)(int); operator F() const { return fn; } };
  struct CI { operator int() const { return 1; } }; }
n::S a, b;
int t() { a = b; n::CP cp; n::Sur sur; n::CI ci; int i = 0; i = ci; return a[0] + a(1) + a->v + cp[0] + sur(3) + i; }
template <class T, class P, class U, class C> int tm(T x, T y, P p, U s, C c) { x = y; int i = 0; i = c; return x[0] + x(1) + x->v + p[0] + s(3) + i; }
int tm1 = tm(n::S{}, n::S{}, n::CP{}, n::Sur{}, n::CI{});
";
    with_unit("wp191_fr2_mfa_member_only_operators_stay_known", src, |u| {
        let n = find_ns(u, "n");
        for phase2 in [false, true] {
            let ops: Vec<_> = operator_exprs(u)
                .into_iter()
                .filter(|o| o.spec.is_some() == phase2)
                .filter(|o| ["=", "[", "(", "->"].contains(&span_text(u, src, o.op_range)))
                .filter(|o| !matches!(o.callee, OperatorCallee::Dependent))
                .collect();
            // `=` (member), `=` (int = class), `[`, `(`, `->`, `[` (built-in),
            // `(` (surrogate).
            assert_eq!(ops.len(), 7, "phase2={phase2}: {ops:#?}");
            let mut builtins = 0;
            for op in &ops {
                match op.callee {
                    OperatorCallee::Function { how: Lookup::Member, .. } => {}
                    OperatorCallee::Builtin => builtins += 1,
                    ref other => panic!("phase2={phase2}: {other:?} in {op:#?}"),
                }
                assert!(
                    op.assoc.as_known().is_some_and(|a| a.namespaces.contains(&n)),
                    "phase2={phase2}: member-only operator stays Known: {op:#?}"
                );
            }
            assert_eq!(builtins, 2, "phase2={phase2}: `cp[0]` and `i = ci`");
        }
    });
}

/// SF-3: a §18.13.1 no-row form in Phase 2. `a = (mk(), lib::e2)` in `ut<int>`
/// is a non-dependent copy (Kiln §21.2 `unshare_temporaries`, `K` has a
/// destructor) of the Phase 1 entry: no second entry and no `Unknown`. The
/// rebuilt dependent `i = c` (`int i`, `C c`) is `Builtin` with the member-only
/// walk set, as in Phase 1.
#[test]
fn wp191_fr2_sf3_phase2_no_row_forms() {
    let src = r"
namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1, e2 }; }
struct K { ~K() {} };
K mk();
template <class T> void ut(T) { lib::E a = lib::e1; a = (mk(), lib::e2); lib::A x{}; bool b = (mk(), x) == x; (void)b; }
template void ut<int>(int);
struct C { operator int() const { return 1; } };
template <class T> int da(T c) { int i = 0; i = c; return i; }
int da1 = da(C{});
";
    with_unit("wp191_fr2_sf3_phase2_no_row_forms", src, |u| {
        let all = operator_exprs(u);
        let unknown: Vec<_> =
            all.iter().filter(|o| matches!(o.callee, OperatorCallee::Unknown(_))).collect();
        assert!(unknown.is_empty(), "no Unknown entries: {unknown:#?}");
        let eqs = walked_with_text(u, src, "=");
        let enum_assign: Vec<_> = eqs
            .iter()
            .filter(|o| span_text(u, src, o.expr_range) == "a = (mk(), lib::e2)")
            .collect();
        assert_eq!(enum_assign.len(), 1, "one entry (Phase 1) for the enum `=`: {enum_assign:#?}");
        assert_eq!(enum_assign[0].spec, None);
        assert_eq!(enum_assign[0].callee, OperatorCallee::Builtin);
        let c_rec = find_decl(u, DeclKind::CXXRecord, "C");
        let int_assign: Vec<_> = eqs
            .iter()
            .filter(|o| o.spec.is_some() && span_text(u, src, o.expr_range) == "i = c")
            .collect();
        assert_eq!(int_assign.len(), 1, "{int_assign:#?}");
        assert_eq!(int_assign[0].callee, OperatorCallee::Builtin);
        assert!(int_assign[0].assoc.as_known().is_some_and(|a| a.classes.contains(&c_rec)));
    });
}

/// WP-191 fix round 2 SF-2: a non-dependent call or `->` copied during
/// substitution (Kiln §21.2: the rebuilt call's `loc` is `begin_loc(callee)`,
/// a rebuilt `operator->` call can sit at the member name) has no `SpecRef`
/// row; the duplicate check finds its main-table row in the `SpecCall`
/// window, so it is not emitted again (it was `Unknown(no-kiln-row)`).
/// The shapes of LLVM's `isReferenceToRange` `LessThan` and `handleErrors`
/// `Payload->isA`.
#[test]
fn wp191_fr2_sf2_rebuilt_call_and_arrow_dedup() {
    let src = r"
namespace std { template <class T = void> struct less { template <class U> bool operator()(U a, U b) const { return a < b; } }; }
struct EI { template <class T> bool isA() const { return true; } virtual ~EI() {} };
template <class T> struct UP { T* p; T* operator->() const { return p; } ~UP() {} };
template <class T> struct SV { bool r(const void* v, const void* f, const void* l) const { std::less<> LessThan; return !LessThan(v, f) && LessThan(v, l); } };
bool x = SV<int>{}.r(nullptr, nullptr, nullptr);
UP<EI> take();
template <class H> bool he(H) { UP<EI> Payload = take(); if (Payload->isA<int>()) return true; return Payload->isA<long>(); }
bool y = he(1);
";
    with_unit("wp191_fr2_sf2_rebuilt_call_and_arrow_dedup", src, |u| {
        let all = operator_exprs(u);
        let unknown: Vec<_> =
            all.iter().filter(|o| matches!(o.callee, OperatorCallee::Unknown(_))).collect();
        assert!(unknown.is_empty(), "no Unknown entries: {unknown:#?}");
        let calls: Vec<_> = all
            .iter()
            .filter(|o| span_text(u, src, o.expr_range).starts_with("LessThan("))
            .collect();
        assert_eq!(calls.len(), 2, "one Phase 1 entry per call: {calls:#?}");
        let arrows: Vec<_> = all.iter().filter(|o| o.kind == OperatorKind::Arrow).collect();
        assert_eq!(arrows.len(), 2, "one Phase 1 entry per `->`: {arrows:#?}");
        for o in calls.iter().chain(&arrows) {
            assert_eq!(o.spec, None);
            assert!(matches!(o.callee, OperatorCallee::Function { .. }), "{o:#?}");
        }
    });
}

/// WP-191 fix round 2 SF-1: Kiln keys the `SpecRef` rows of an in-class
/// `static const` member's initialiser and of an enum's enumerators on the
/// enclosing class specialization; the walk visits them under the member's
/// own key. The two keys are mapped, so these entries are Kiln-backed (they
/// were `Unknown(no-kiln-row)`, and the class-keyed rows were reported as
/// `unwalked-spec-row`). A `constexpr` static member and an anonymous-union
/// member's NSDMI keep their own key. clang: dropping `q::operator*` makes
/// `s` and `e1` 4, not 6 (`clang/sf1.cpp` in the FR2 scratch).
#[test]
fn wp191_fr2_sf1_class_keyed_member_rows() {
    let src = r"
namespace q { struct K { constexpr K(int) {} constexpr operator int() const { return 2; } };
constexpr int operator*(K, K) { return 6; } }
template<class T> struct N {
  enum { w = sizeof(T)*8 };
  static const int d = w - 1;
  enum E { e1 = T(2) * T(3) };
  static constexpr int s = T(1) * T(2);
  union { int a = T(1) * T(4); };
};
N<q::K> nk; int n1 = N<int>::d; int n2 = N<q::K>::s + N<q::K>::e1 + nk.a;
";
    with_unit("wp191_fr2_sf1_class_keyed_member_rows", src, |u| {
        let all = operator_exprs(u);
        let unknown: Vec<_> =
            all.iter().filter(|o| matches!(o.callee, OperatorCallee::Unknown(_))).collect();
        assert!(unknown.is_empty(), "no Unknown entries: {unknown:#?}");
        let n_rec = find_decl(u, DeclKind::CXXRecord, "N");
        let ns_q = find_decl(u, DeclKind::Namespace, "q");
        let k_rec = find_decl(u, DeclKind::CXXRecord, "K");
        let minus: Vec<_> =
            walked_with_text(u, src, "-").into_iter().filter(|o| o.spec.is_some()).collect();
        assert_eq!(minus.len(), 2, "`w - 1` in N<q::K> and N<int>: {minus:#?}");
        for o in &minus {
            assert_eq!(o.callee, OperatorCallee::Builtin);
            // `N<…>` (the specialization) and the unnamed enum of `w`.
            assert!(
                o.assoc.as_known().is_some_and(|a| a.classes.len() == 1
                    && a.classes[0] != n_rec
                    && a.enums.len() == 1),
                "{o:#?}"
            );
        }
        let stars: Vec<_> = walked_with_text(u, src, "*")
            .into_iter()
            .filter(|o| o.spec.is_some() && span_text(u, src, o.expr_range) != "sizeof(T)*8")
            .collect();
        assert_eq!(stars.len(), 3, "`e1`, `s` and `a` in N<q::K>: {stars:#?}");
        for o in &stars {
            assert!(matches!(o.callee, OperatorCallee::Function { .. }), "{o:#?}");
            assert!(known_has(o, ns_q, k_rec), "{o:#?}");
        }
    });
}

/// WP-191 fix round 2 MF-C: a `SPEC_BUILTIN` row with no ADL set is
/// skipped only where Phase 2 visited its `(spec, loc)` and found it
/// non-overloadable. A class operand's member-only `[]` (`CP` converts to
/// `const int*`) in positions the walk does not reach in a specialization
/// is reported, not dropped: `alignas`, `explicit(bool)`, an
/// alias-declaration, a requires-clause and a class template's default
/// template argument. `noexcept(…)` is walked and matched. Non-overloadable
/// rows the walk did visit (a call through a function pointer, a rebuilt
/// `ptr->m`, folds over `int` with one, two or no elements) stay excused.
/// clang (`clang/mfc_hole.cpp`): every position is well-formed.
#[test]
fn wp191_fr2_mfc_unvisited_adl_none_rows_reported() {
    let src = r"
struct CP { operator const int*() const { return nullptr; } };
template <class T> struct K {
  alignas(sizeof(T{}[0])) int al;
  explicit(sizeof(T{}[0]) == 4) K(int) {}
  K() = default;
  using U = decltype(T{}[0]);
};
K<CP> k1;
template <class T> requires (sizeof(T{}[0]) == 4) void rq(T) {}
void call_rq() { rq(CP{}); }
template <class T> struct NX { void h() noexcept(noexcept(T{}[0])) {} };
template <class T, int N = sizeof(T{}[0])> struct DT { int v = N; };
void use_nx() { NX<CP>{}.h(); DT<CP> d; (void)d; }
template<class F> int fp(F p) { return p(1); } int g(int); int x1 = fp(g);
struct S { int m; }; template<class T> int pm(T t) { return t->m; } S s; int x2 = pm(&s);
template<class... T> int fo(T... t) { return (t + ...); } int x3 = fo(1); int x4 = fo(1, 2);
template<class... T> bool fe(T... t) { (... , t); return (t && ...) || (... || t); } bool x5 = fe();
";
    with_unit("wp191_fr2_mfc_unvisited_adl_none_rows_reported", src, |u| {
        let all = operator_exprs(u);
        let at = |needle: &str| src.find(needle).expect("needle") + needle.find('[').unwrap();
        let spec_entries = |o: usize| -> Vec<&OperatorExpr> {
            all.iter().filter(|e| e.spec.is_some() && off(u, e.op_range.lo) == o).collect()
        };
        for needle in [
            "alignas(sizeof(T{}[0]))",
            "explicit(sizeof(T{}[0])",
            "decltype(T{}[0])",
            "requires (sizeof(T{}[0])",
            "int N = sizeof(T{}[0])",
        ] {
            let es = spec_entries(at(needle));
            assert_eq!(es.len(), 1, "{needle}: one Phase 2 entry: {es:#?}");
            assert!(
                es[0].callee == OperatorCallee::Unknown("operator/unwalked-spec-row")
                    || es[0].callee == OperatorCallee::Builtin,
                "{needle}: reported or matched: {es:#?}"
            );
        }
        let nx = spec_entries(at("noexcept(T{}[0])"));
        assert_eq!(nx.len(), 1, "{nx:#?}");
        assert_eq!(nx[0].callee, OperatorCallee::Builtin);
        // The excused non-overloadable rows produce no entry at all.
        let tail = src.find("template<class F>").unwrap();
        let late: Vec<_> =
            all.iter().filter(|e| e.spec.is_some() && off(u, e.op_range.lo) >= tail).collect();
        assert!(late.is_empty(), "no reports for visited non-overloadable rows: {late:#?}");
    });
}

/// WP-191 fix round 2 SF-5: Phase 1 walks `alignas`, `explicit(bool)`, an
/// alias-declaration in a class template and constructor initialisers
/// (a class-template constructor and a constructor template), giving each
/// dependent operator a `Dependent` entry at Kiln's token; the walk
/// visits a dependent `p->~T()`'s `->`; fix round 3 MF-1 walks a call's
/// explicit template argument (`gi<(T::v ^ 1)>`) and the type of a
/// functional cast or temporary object (`I2<(T::c | 1)>{}`); and a main-table
/// DEPENDENT row the walk never reaches (a dependent `_BitInt` width, which
/// no `written_exprs` holds) is reported as
/// `Unknown(operator/unwalked-dependent-row)`, never dropped. Fix round 3
/// SF-c: the same shapes written through macro arguments.
#[test]
fn wp191_fr2_sf5_dependent_rows_walked_or_reported() {
    for mac in [false, true] {
        let src =
            if mac { format!("#define ID(x) x\n{SF5_SRC}") } else { SF5_SRC.replace("ID(", "(") };
        sf5_check(&src, mac);
    }
}

const SF5_SRC: &str = r"
template <class T> struct K {
  alignas(ID(T::a * 2)) int al;
  explicit(ID(T::b + 1) > 2) K(int) {}
  using U = decltype(ID(T() - T()));
  T m;
  K(T a, T b) : m(ID(a / b)) {}
  template <class V> K(V v) : m(ID(v % 3)) {}
  void d(T* p) { ID(p->~T()); }
};
template <int N> int gi(int x) { return x + N; }
template <class T> int ex(int x) { return gi<(ID(T::v ^ 1))>(x); }
template <class T> void bi() { _BitInt(ID(T::w & 7)) x = 0; (void)x; }
template <int N> struct I2 {};
template <class T> auto ct() { return I2<(ID(T::c | 1))>{}; }
template <class T> auto ct2() { return I2<(ID(T::c << 1))>(); }
";

fn sf5_check(src: &str, mac: bool) {
    let name = if mac { "wp191_fr2_sf5_macro" } else { "wp191_fr2_sf5_direct" };
    with_unit(name, src, |u| {
        let all = operator_exprs(u);
        let main: Vec<&OperatorExpr> = all.iter().filter(|e| e.spec.is_none()).collect();
        let at =
            |needle: &str, op: &str| src.find(needle).expect("needle") + needle.find(op).unwrap();
        let entries = |o: usize| -> Vec<&&OperatorExpr> {
            main.iter().filter(|e| off(u, e.op_range.lo) == o).collect()
        };
        for (needle, op) in [
            ("T::a * 2", "*"),
            ("T::b + 1", "+"),
            ("T() - T()", "-"),
            ("a / b", "/"),
            ("v % 3", "%"),
            ("T::v ^ 1", "^"),
            ("T::c | 1", "|"),
            ("T::c << 1", "<<"),
        ] {
            let es = entries(at(needle, op));
            assert_eq!(es.len(), 1, "{needle} mac={mac}: one Phase 1 entry: {main:#?}");
            assert_eq!(es[0].callee, OperatorCallee::Dependent, "{needle} mac={mac}: {es:#?}");
        }
        // `p` is a `T*`: the `->` cannot be overloaded, so no entry, and
        // its DEPENDENT row is visited (not reported).
        assert!(entries(at("p->~T()", "->")).is_empty(), "{main:#?}");
        // Kiln WP-3736 exposes `DependentBitInt`'s written width in `written_exprs`,
        // so `T::w & 7` is now walked as `OperatorCallee::Dependent` (zero unwalked rows).
        let bi = entries(at("T::w & 7", "&"));
        assert_eq!(bi.len(), 1, "mac={mac}: DependentBitInt width walked: {main:#?}");
        assert_eq!(bi[0].callee, OperatorCallee::Dependent);
        let reported: Vec<_> =
            main.iter().filter(|e| matches!(e.callee, OperatorCallee::Unknown(_))).collect();
        assert!(reported.is_empty(), "mac={mac}: no unwalked dependent rows: {reported:#?}");
    });
}

/// WP-191 fix round 3 MF-1 (the class: a main-table operator row that
/// becomes neither an entry nor a report). The operator in every
/// non-template position that can hold one, at namespace scope and in a
/// function, directly and through a macro argument (SF-c): each `ga == ga`
/// and `gm += 1` is walked and answered `Known` with clang's callee.
/// Clang (`-DADD`): without ADD the global template is chosen, with ADD the
/// `lib` overload found only by ADL wins, in every position. A `_BitInt`
/// width, which no AST node kept until the pin `76435783a` (reported as
/// `Unknown(operator/unwalked-main-row)`), is kept as written from Kiln
/// WP-3784 (`BitInt.width_expr`), so its call operator is walked and
/// matched to Kiln's member row (WP-218); the `->` of Error.h's
/// `(*getErrorStorage())->template isA<ErrT>()` gets its own token and
/// resolves to `UP::operator->()` since Kiln WP-5475.
#[test]
fn wp191_fr3_mf1_positions_walked_or_reported() {
    for add in [false, true] {
        let src = format!("{}{MF1_SRC}", if add { "#define ADD\n" } else { "" });
        let name = if add { "wp191_fr3_mf1_add" } else { "wp191_fr3_mf1" };
        with_unit(name, &src, |u| {
            let ast = u.ast();
            let lib = find_ns(u, "lib");
            let rec_a = find_decl(u, DeclKind::CXXRecord, "A");
            let all = operator_exprs(u);
            let main: Vec<&OperatorExpr> = all.iter().filter(|e| e.spec.is_none()).collect();
            let at = |o: usize| -> Vec<&&OperatorExpr> {
                main.iter().filter(|e| off(u, e.op_range.lo) == o).collect()
            };
            let mut n = 0;
            for (needle, tok) in [("ga == ga", "=="), ("(a == a)", "=="), ("gm += 1", "+=")] {
                for (i, _) in src.match_indices(needle) {
                    n += 1;
                    let o = i + needle.find(tok).unwrap();
                    let es = at(o);
                    assert_eq!(es.len(), 1, "add={add} `{needle}`@{o}: {main:#?}");
                    let OperatorCallee::Function { decl, how, .. } = es[0].callee else {
                        panic!("add={add} `{needle}`@{o}: {es:#?}")
                    };
                    let in_lib = ast
                        .decls
                        .get(decl)
                        .ctx()
                        .is_some_and(|c| ast.primary_context(c) == ast.primary_context(lib));
                    assert_eq!(in_lib, add, "add={add} `{needle}`@{o}: {es:#?}");
                    assert_eq!(how == Lookup::Adl, add, "add={add} `{needle}`@{o}: {es:#?}");
                    assert!(known_has(es[0], lib, rec_a), "add={add} `{needle}`@{o}: {es:#?}");
                }
            }
            assert_eq!(n, 37, "every probe position");
            let bw: Vec<usize> = src
                .match_indices("L{}()")
                .map(|(i, _)| i + 3)
                .chain(src.match_indices("8; }()").map(|(i, _)| i + 4))
                .collect();
            assert_eq!(bw.len(), 4);
            for &o in &bw {
                let es = at(o);
                assert_eq!(es.len(), 1, "add={add} _BitInt `(`@{o}: {main:#?}");
                assert!(
                    matches!(es[0].callee, OperatorCallee::Function { how: Lookup::Member, .. }),
                    "add={add} _BitInt `(`@{o}: {es:#?}"
                );
            }
            let unknown: Vec<_> =
                main.iter().filter(|e| matches!(e.callee, OperatorCallee::Unknown(_))).collect();
            assert!(unknown.is_empty(), "add={add}: the _BitInt widths are walked: {unknown:#?}");
            let arrow = at(src.find(")->template isA").unwrap() + 1);
            assert_eq!(arrow.len(), 1, "add={add}: {main:#?}");
            // Kiln WP-5475 (2fc858672): `(*getS())` has non-dependent type `UP&`,
            // so `operator->` resolves to `UP::operator->()` on the pattern node
            // even though the member `isA<E>` is a dependent template-id.
            let up = find_decl(u, DeclKind::CXXRecord, "UP");
            let OperatorCallee::Function { decl, how: Lookup::Member, .. } = arrow[0].callee else {
                panic!("add={add}: expected resolved UP::operator->(): {:?}", arrow[0].callee)
            };
            assert_eq!(
                ast.decls.get(decl).ctx().map(|c| ast.primary_context(c)),
                Some(ast.primary_context(up)),
                "add={add}: expected UP::operator->(): {:?}",
                arrow[0]
            );
            assert_eq!(arrow[0].kind, OperatorKind::Arrow);
            assert_eq!(span_text(u, &src, arrow[0].op_range), "->");
        });
    }
}

const MF1_SRC: &str = r#"// WP-191 FR3 MF-1 variants: an operator in every non-template position that
// can hold one. Without ADD the global template operator== is chosen (int,
// value 1). ADD adds a non-template lib::operator== (long, value 2), found
// only by ADL, which wins: so `lib` is associated in every position.
template <class U, class V> constexpr bool same = false;
template <class U> constexpr bool same<U, U> = true;
template <int N> struct I { static constexpr int value = N; };
template <class X> struct PP { X a, b; };
template <class X> constexpr PP<X> pairof(X x) { return {x, x}; }
namespace lib { struct A {}; }
template <class T> constexpr int operator==(const T&, const T&) { return 1; }
#ifdef ADD
namespace lib { constexpr long operator==(A, A) { return 2; } }
#define W 2
#define WT long
#else
#define W 1
#define WT int
#endif
constexpr lib::A ga{};
// array bound (namespace scope and in a function)
int arr[ga == ga];
static_assert(sizeof(arr) == W * sizeof(int));
void farr() { int a2[ga == ga]; static_assert(sizeof(a2) == W * sizeof(int)); }
// bit-field width
struct BF { unsigned b : 4 * (ga == ga); };
constexpr BF bf{(1u << (4 * W)) - 1};
static_assert(bf.b == (1u << (4 * W)) - 1);
// alignas
struct AL { alignas(8 * (ga == ga)) char c; };
static_assert(alignof(AL) == 8 * W);
// noexcept(...)
void ne() noexcept((ga == ga) == 2);
static_assert(noexcept(ne()) == (W == 2));
// a default argument
constexpr long da(long b = ga == ga) { return b; }
static_assert(da() == W);
// a default member initializer
struct DM { long m = ga == ga; };
static_assert(DM{}.m == W);
// an enumerator value
enum En { en1 = ga == ga };
static_assert(en1 == W);
// a requires-clause of a non-template member (of a class template)
template <class T> struct RQ {
  static constexpr int f() requires ((ga == ga) == 2) { return 2; }
  static constexpr int f() requires ((ga == ga) == 1) { return 1; }
};
static_assert(RQ<int>::f() == W);
// a static_assert in a class
struct SA { static_assert((ga == ga) == W); };
// a lambda's trailing return type
auto lt = []() -> decltype(ga == ga) { return 0; };
static_assert(same<decltype(lt()), WT>);
// a structured binding initializer
auto [sb1, sb2] = pairof(ga == ga);
static_assert(same<decltype(sb1), WT>);
// if constexpr
constexpr int ic() { if constexpr ((ga == ga) == 2) return 2; else return 1; }
static_assert(ic() == W);
// a template argument of an alias, of a variable template and of a concept-id
template <int N> using AL2 = I<N>;
static_assert(AL2<(ga == ga)>::value == W);
AL2<(ga == ga)> al2v;
static_assert(same<decltype(al2v), I<W>>);
template <int N> constexpr int VT = N;
static_assert(VT<(ga == ga)> == W);
template <class X, int N> concept CC = N == 2;
static_assert(CC<int, (ga == ga)> == (W == 2));
// the re-check's MF-1 probes: static_assert, a variable initializer, sizeof
// in a template argument, decltype in a template argument (namespace scope
// and in a function)
static_assert(same<decltype(ga == ga), WT>);
bool bsa = same<decltype(ga == ga), WT>;
template <int N> constexpr int g() { return N; }
static_assert(g<sizeof(ga == ga)>() == sizeof(WT));
void fn() {
  static_assert(same<decltype(ga == ga), WT>);
  static_assert(g<sizeof(ga == ga)>() == sizeof(WT));
  bool b2 = same<decltype(ga == ga), WT>;
  (void)b2;
}
// an enable_if attribute on a non-template function
int f3n(lib::A a) __attribute__((enable_if((a == a) == W, ""))) { return 0; }
int f3b = f3n(lib::A{});
// decltype(a += 1) in a template argument, at namespace scope and in a
// function. Without ADD the global template (int -> long) is chosen; ADD
// adds an exact lib::operator+= found only by ADL.
template <class T> constexpr T& operator+=(T& t, long) { return t; }
#ifdef ADD
namespace lib { constexpr long operator+=(A&, int) { return 2; } }
#define WP long
#else
#define WP lib::A&
#endif
lib::A gm;
static_assert(same<decltype(gm += 1), WP>);
bool bpe = same<decltype(gm += 1), WP>;
void fpe() { static_assert(same<decltype(gm += 1), WP>); }
// a _BitInt width (walked since Kiln WP-3784 keeps it; reported before),
// namespace scope and in a function
struct L { constexpr int operator()() const { return 8; } };
unsigned _BitInt(L{}()) bw1 = 0;
_BitInt([] { return 8; }()) bw2 = 0;
void fbw() { unsigned _BitInt(L{}()) bw3 = 0; _BitInt([] { return 8; }()) bw4 = 0; (void)bw3; (void)bw4; }
static_assert(sizeof(bw1) == 1);
// the Error.h shape: `->` on non-dependent `UP` whose member is a dependent
// template-id (Kiln WP-5475 keeps the resolved `UP::operator->()` callee)
struct EB { template <class T> bool isA() const { return true; } };
struct UP { EB* operator->() const { return nullptr; } };
template <class T> struct Exp { UP s; UP* getS() { return &s; } template <class E> bool f() { return (*getS())->template isA<E>(); } };
bool exv = Exp<int>{}.f<int>();
// SF-c / the macro-argument variant of the MF-1 positions
#define ID(x) x
int marr[ID(ga == ga)];
static_assert(sizeof(marr) == W * sizeof(int));
static_assert(same<decltype(ID(ga == ga)), WT>);
void fm() { static_assert(g<sizeof(ID(ga == ga))>() == sizeof(WT)); }
enum Em { em1 = ID(ga == ga) };
static_assert(em1 == W);
// a type trait's type operand, a functional cast's and a temporary
// object's type, and a diagnose_if condition
static_assert(__is_same(decltype(ga == ga), WT));
static_assert(I<(ga == ga)>{}.value == W);
static_assert(I<(ga == ga)>().value == W);
void fct() { static_assert(__is_same(decltype(I<(ga == ga)>{}), I<W>)); }
void dg(lib::A a) __attribute__((diagnose_if((a == a) == 3, "never", "warning")));
void udg() { dg(lib::A{}); }
"#;

/// WP-191 fix round 3 MF-2 (Kiln K5): an `explicit(bool)` whose operator
/// depended on the function template's own parameters had no Kiln
/// `SpecRef` row until the pin `76435783a`, so each specialization of a
/// constructor template, a deduction guide or a conversion function
/// template whose pattern's `explicit` held a Phase 1 `Dependent` entry
/// failed closed with `Unknown(operator/explicit-spec-no-row)`; one
/// depending only on the class's `T` is reported keyed on the class
/// (`Unknown(operator/unwalked-spec-row)`). From Kiln WP-3794 every shape
/// here has its row, and every entry is `unwalked-spec-row`: the walk has
/// no instantiated explicit-specifier to check the row against (WP-218). Clang (`-DADD`): the operator,
/// found by ADL, flips `__is_convertible` and copy-init CTAD. Covers the
/// template's own parameters, the class's `T`, both, a macro, a nested
/// class template, and the re-check's shapes.
#[test]
fn wp191_fr3_mf2_explicit_specs_fail_closed() {
    for add in [false, true] {
        let src = format!("{}{MF2_SRC}", if add { "#define ADD\n" } else { "" });
        let name = if add { "wp191_fr3_mf2_add" } else { "wp191_fr3_mf2" };
        with_unit(name, &src, |u| {
            let all = operator_exprs(u);
            let un = OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW);
            for (needle, tok, want) in [
                ("U{} == U{}) E(", "==", &un),
                ("T{} == T{}) KT(", "==", &un),
                ("T{} == T{}) KTU(", "==", &un),
                ("T{} == U{}) KB(", "==", &un),
                ("EXPL(U{} == U{})", "==", &un),
                ("U{} == U{}) N(", "==", &un),
                ("U{} == U{}) G(U)", "==", &un),
                ("U{} == U{}) operator U", "==", &un),
                ("U{}[0]) == 4) P(", "[", &un),
                ("U{}[0]) == 4) K2(", "[", &un),
                ("T{}[0]) == 4) G2(", "[", &un),
                ("U{} + U{}", "+", &un),
            ] {
                let o = src.find(needle).expect(needle) + needle.find(tok).unwrap();
                let p1: Vec<_> =
                    all.iter().filter(|e| e.spec.is_none() && off(u, e.op_range.lo) == o).collect();
                assert_eq!(p1.len(), 1, "add={add} {needle}: {p1:#?}");
                assert_eq!(p1[0].callee, OperatorCallee::Dependent, "add={add} {needle}");
                let p2: Vec<_> =
                    all.iter().filter(|e| e.spec.is_some() && off(u, e.op_range.lo) == o).collect();
                assert!(
                    p2.iter().any(|e| &e.callee == want),
                    "add={add} {needle}: fails closed with {want:?}: {p2:#?}"
                );
                if &un == want {
                    assert!(p2.iter().all(|e| e.callee == un), "add={add} {needle}: {p2:#?}");
                }
                for e in &p2 {
                    assert!(e.callee == un, "add={add} {needle}: {e:#?}");
                    assert!(e.assoc.as_known().is_none(), "add={add} {needle}: {e:#?}");
                }
            }
        });
    }
}

const MF2_SRC: &str = r"// WP-191 FR3 MF-2 variants: the operator in an explicit(bool) is resolved by
// ADL at each specialization and decides convertibility. ADD adds a better
// match in a's namespace and flips the answer.
namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
#ifdef ADD
namespace a { constexpr bool operator==(X, X) { return false; } }
#define WANT true
#else
#define WANT false
#endif
// on the constructor template's own parameter
struct E { template <class U> explicit(U{} == U{}) E(U) {} };
static_assert(__is_convertible(a::X, E) == WANT);
// on the class's T (a non-template constructor of a class template)
template <class T> struct KT { explicit(T{} == T{}) KT(int) {} };
static_assert(__is_convertible(int, KT<a::X>) == WANT);
// on the class's T, in a constructor template
template <class T> struct KTU { template <class U> explicit(T{} == T{}) KTU(U*) {} };
static_assert(__is_convertible(int*, KTU<a::X>) == WANT);
// on both
template <class T> struct KB { template <class U> explicit(T{} == U{}) KB(U) {} };
static_assert(__is_convertible(a::X, KB<a::X>) == WANT);
// inside a macro
#define EXPL(c) explicit(c)
struct EM { template <class U> EXPL(U{} == U{}) EM(U) {} };
static_assert(__is_convertible(a::X, EM) == WANT);
// in a nested class template
template <class T> struct O { template <class V> struct N { template <class U> explicit(U{} == U{}) N(U) {} }; };
static_assert(__is_convertible(a::X, O<int>::N<int>) == WANT);
// a deduction guide
template <class T> struct G { template <class U> G(U) {} };
template <class U> explicit(U{} == U{}) G(U) -> G<int>;
G g1{a::X{}};
// a conversion function template
struct CV { template <class U> explicit(U{} == U{}) operator U() const { return U{}; } };
static_assert(__is_convertible(CV, a::X) == WANT);
// the re-check's MF-2 shapes (operands of a pointer-converting class)
struct CP { operator const int*() const { return nullptr; } };
struct P { template <class U> explicit(sizeof(U{}[0]) == 4) P(U) {} };
P p1{CP{}};
template <class T> struct K2 { template <class U> explicit(sizeof(U{}[0]) == 4) K2(U) {} };
K2<int> k21{(int*)nullptr};
K2<int> k22{CP{}};
template <class T> struct G2 { G2(T) {} };
template <class T> explicit(sizeof(T{}[0]) == 4) G2(T) -> G2<T>;
G2 g21{CP{}};
namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } }
template <class T> struct KR { explicit(sizeof(T{} == T{}) == 1) KR(int) {} template <class U> explicit(sizeof(U{} + U{}) > 0) KR(U, U) {} };
KR<lib::A> kr1{1};
KR<int> kr2{lib::A{}, lib::A{}};
";

/// Whether an `Unknown` cause is the fail-closed entry of an operator in an
/// `explicit(expr)` of a function template specialization: Kiln's `SpecRef`
/// row there, which the walk has no instantiated explicit-specifier to check
/// against (`unwalked-spec-row`; Kiln WP-3794 records it from the pin
/// `76435783a`, WP-218). Before that pin Kiln K5 gave no row at all and the
/// walk reported `operator/explicit-spec-no-row`, whose emitter WP-218 fix
/// round 1 deleted (SF-3: it fired for no shape).
fn k5_entry(c: &str) -> bool {
    c == CAUSE_UNWALKED_SPEC_ROW
}

/// The `Unknown` operator entries of `u`, as (cause, token text).
fn unknown_entries(u: &Unit<'_>) -> Vec<(&'static str, String)> {
    operator_exprs(u)
        .into_iter()
        .filter_map(|e| match e.callee {
            OperatorCallee::Unknown(c) => Some((c, any_span_text(u, e.op_range))),
            _ => None,
        })
        .collect()
}

/// WP-218 (Kiln WP-3794, K6 fixed): Kiln's synthesized deduction guides
/// (an alias template's, the implicit guides of constructors and
/// constructor templates) keep the value-dependent `explicit(expr)` of
/// their source and evaluate it per specialization, so copy-initialization
/// with class template argument deduction deduces clang's type. Until the
/// pin `76435783a` Kiln read each as `explicit(true)` (the `ADD` answer
/// in both runs) and Slip refused the unit (`synth-guide-explicit.k6`,
/// removed). The source's `static_assert`s are clang 19's answers
/// (compiled and run, `.build/impl-pin140/clang/sld/t.cpp`, with and
/// without `-DADD`): without `ADD` `v1`, `v2`, `v3`, `v4` deduce
/// `G<long>`, `G<long>`, `C<int>`, `H<a::X>`; with it `G<a::X>`,
/// `G<a::X>`, ill-formed, `H<W<a::X>>`. Kiln parses the unit cleanly, so
/// it deduces the same, and no operator entry is `Unknown` but the user
/// guide's specialization's K5 entries (fail-closed; `unwalked-spec-row`
/// since WP-218).
/// The inherited-constructor shapes (P2582) are left out: clang 19 has no
/// P2582.
#[test]
fn wp218_k6_synthesized_guides_deduce_as_clang() {
    for add in [false, true] {
        let src = format!("{}{SLD1_PRE}{SLD1_SRC}", if add { "#define ADD\n" } else { "" });
        let name = if add { "wp218_k6_add" } else { "wp218_k6" };
        with_unit(name, &src, |u| {
            let got = unknown_entries(u);
            assert!(got.iter().all(|(c, _)| k5_entry(c)), "add={add}: {got:?}");
        });
    }
}

/// The prelude of the SL-d1 and SL-e1 sources: the operator in each
/// `explicit(expr)` is found by ADL, and `ADD` adds a better match in `a`
/// (false) for the global template (true). `WANT` is the answer without
/// `ADD`.
const SLD1_PRE: &str = r"namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
#ifdef ADD
namespace a { constexpr bool operator==(X, X) { return false; } }
#define WANT false
#else
#define WANT true
#endif
template <class A, class B> struct Pr { A a; B b; };
template <class T> struct W { T t; };
";

const SLD1_SRC: &str = r"// through an alias template and an alias of an alias (the user guide's
// explicit decides)
template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
template <class U> explicit(!(U{} == U{})) G(U) -> G<long>;
template <class T> using GA = G<T>;
template <class T> using GAA = GA<T>;
GA v1 = a::X{};
static_assert(__is_same(decltype(v1), G<long>) == WANT);
static_assert(__is_same(decltype(v1), G<a::X>) == !WANT);
GAA v2 = a::X{};
static_assert(__is_same(decltype(v2), decltype(v1)));
// the implicit guide of a constructor template (ill-formed with ADD), of a
// non-template constructor of a class template
template <class T> struct C { constexpr C(T) {} template <class U> constexpr explicit(!(U{} == U{})) C(Pr<T, U>) {} };
#ifndef ADD
C v3 = Pr<int, a::X>{};
static_assert(__is_same(decltype(v3), C<int>));
#endif
template <class T> struct H { constexpr H(T) {} constexpr explicit(!(T{} == T{})) H(W<T>) {} };
H v4 = W<a::X>{};
static_assert(__is_same(decltype(v4), H<a::X>) == WANT);
static_assert(__is_same(decltype(v4), H<W<a::X>>) == !WANT);
// the copy deduction candidate, aggregate deduction
constexpr H<a::X> h0{a::X{}};
H v6 = h0;
static_assert(__is_same(decltype(v6), H<a::X>));
template <class T> struct Ag { T t; };
Ag v7 = {a::X{}};
static_assert(__is_same(decltype(v7), Ag<a::X>));
// an alias in another namespace
namespace n { template <class T> using GN = ::G<T>; }
n::GN v8 = a::X{};
static_assert(__is_same(decltype(v8), decltype(v1)));
// the sites: a function template's (deduced in its specialization), a
// range-for variable, an if init-statement, a static data member, a
// template parameter of deduced class type
template <class T> constexpr int f(T t) {
  GA vf = t;
  static_assert(__is_same(decltype(vf), decltype(v1)));
  return 1;
}
constexpr int use = f(a::X{});
inline void loops() {
  a::X arr[1] = {};
  for (GA vr : arr) static_assert(__is_same(decltype(vr), decltype(v1)));
  if (GA vi = a::X{}; true) static_assert(__is_same(decltype(vi), decltype(v1)));
}
struct S { static inline GA vs = a::X{}; };
static_assert(__is_same(decltype(S::vs), decltype(v1)));
template <GA P> struct NTA { static constexpr auto p = P; };
NTA<1L> nta;
static_assert(__is_same(decltype(NTA<1L>::p), const G<long>));
// direct-initialization, where a guide's explicit does not matter
GA d1(a::X{});
static_assert(__is_same(decltype(d1), G<long>));
GA d2{a::X{}};
static_assert(__is_same(decltype(d2), G<long>));
inline auto d3 = GA(a::X{});
static_assert(__is_same(decltype(d3), G<long>));
";

/// WP-218 (Kiln WP-3794, K6 fixed): the shapes WP-191 fix round 4 refused
/// or let through. Literal `explicit(true)`/`explicit(false)` guides; a
/// class template's own user guide with a value-dependent explicit and
/// its alias template's deduction; a value-dependent explicit that is not
/// type-dependent (`sizeof` is a `size_t` whatever `T` is). Each source's
/// `static_assert`s are clang 19's answers (compiled and run,
/// `.build/impl-pin140/clang/sld/t_{literal,guide,vdep}.cpp`, with and
/// without `-DADD`); Kiln parses each cleanly. The user guide's
/// specialization still fails closed with its K5 entry at its `==`
/// (`unwalked-spec-row` since WP-218).
#[test]
fn wp218_k6_guide_shapes_deduce_as_clang() {
    for add in [false, true] {
        let def = if add { "#define ADD\n" } else { "" };
        let literal = format!("{def}{SLD1_PRE}{SLD1_LITERAL_SRC}");
        with_unit("wp218_k6_literal", &literal, |u| {
            assert_eq!(unknown_entries(u), [], "add={add}: literal explicit-specifiers");
        });
        let src = format!("{def}{SLD1_PRE}{SLD1_GUIDE_SRC}");
        let name = if add { "wp218_k6_guide_add" } else { "wp218_k6_guide" };
        with_unit(name, &src, |u| {
            let got = unknown_entries(u);
            assert!(got.iter().all(|(c, _)| k5_entry(c)), "add={add}: {got:?}");
            let o = src.find("U{} == U{})) G(U)").unwrap() + "U{} ".len();
            let k5: Vec<_> = operator_exprs(u)
                .into_iter()
                .filter(|e| e.spec.is_some() && off(u, e.op_range.lo) == o)
                .collect();
            assert!(
                k5.iter().any(|e| matches!(e.callee, OperatorCallee::Unknown(c) if k5_entry(c))),
                "add={add}: the user guide's specialization: {k5:#?}"
            );
        });
        let src = format!("{def}{SLD1_PRE}{SLD1_VDEP_SRC}");
        let name = if add { "wp218_k6_vdep_add" } else { "wp218_k6_vdep" };
        with_unit(name, &src, |u| {
            let got = unknown_entries(u);
            assert!(got.iter().all(|(c, _)| k5_entry(c)), "add={add}: {got:?}");
        });
    }
}

const SLD1_VDEP_SRC: &str = r"template <class T> struct Z {
  constexpr Z(T) {}
  constexpr explicit(sizeof(char[(T{} == T{}) ? 1 : 2]) == 1) Z(W<T>) {}
};
Z z1 = W<a::X>{};
static_assert(__is_same(decltype(z1), Z<W<a::X>>) == WANT);
static_assert(__is_same(decltype(z1), Z<a::X>) == !WANT);
template <class T> using ZA = Z<T>;
ZA z2 = W<a::X>{};
static_assert(__is_same(decltype(z2), decltype(z1)));
";

const SLD1_LITERAL_SRC: &str = r"template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
template <class U> explicit(false) G(U*) -> G<long>;
template <class U> explicit(true) G(W<U>) -> G<int>;
template <class T> using GA = G<T>;
GA v9 = (a::X*)nullptr;
static_assert(__is_same(decltype(v9), G<long>));
GA v9b = W<a::X>{};
static_assert(__is_same(decltype(v9b), G<W<a::X>>));
template <class T> struct H { constexpr H(T) {} explicit(true) H(W<T>) {} };
H v9c = W<a::X>{};
static_assert(__is_same(decltype(v9c), H<W<a::X>>));
";

const SLD1_GUIDE_SRC: &str = r"template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
template <class U> explicit(!(U{} == U{})) G(U) -> G<long>;
G g1 = a::X{};
static_assert(__is_same(decltype(g1), G<long>) == WANT);
static_assert(__is_same(decltype(g1), G<a::X>) == !WANT);
template <class T> using GA = G<T>;
GA g2 = a::X{};
static_assert(__is_same(decltype(g2), decltype(g1)));
template <class T> struct K { constexpr K(T) {} };
K g4 = a::X{};
static_assert(__is_same(decltype(g4), K<a::X>));
";

/// WP-218 (Kiln WP-3794, K6 fixed): re-check d's shapes, verbatim
/// (`.build/review-191/d/clang/q2_alias.cpp`, `q2_implicit_guide.cpp`, and
/// `q2_spec_exprs.cpp` lines 31-36). Clang 19 accepts each with and
/// without `ADD` but `q2_implicit_guide` with `ADD`, where no guide is
/// viable for copy-initialization
/// (`.build/impl-pin140/clang/sld/SLD1_Q2_*.cpp`). Kiln agrees on all
/// six: the five clang accepts parse cleanly (their `static_assert`s
/// hold), and the sixth is diagnosed. Until the pin `76435783a` Kiln
/// diagnosed the three without `ADD` (K6).
#[test]
fn wp218_k6_recheck_shapes() {
    let mut parsed = Vec::new();
    for (file, src) in [
        ("q2_alias", SLD1_Q2_ALIAS),
        ("q2_implicit_guide", SLD1_Q2_IMPLICIT),
        ("q2_spec_exprs_34", SLD1_Q2_LINE34),
    ] {
        for add in [false, true] {
            let src = format!("{}{src}", if add { "#define ADD\n" } else { "" });
            let dir = tree(&format!("wp218_k6_{file}_{add}"));
            std::fs::write(dir.join("main.cpp"), &src).unwrap();
            let argv: Vec<String> = ["clang++", "-std=c++20", "-I.", "main.cpp"]
                .iter()
                .map(|s| (*s).to_owned())
                .collect();
            let (shard, r) =
                parse_observer_with(&observer(&dir, &argv), Phase::Map, 1, options(), |u| {
                    unknown_entries(u)
                })
                .unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            if shard.outcome.status == Status::Ok {
                let got = r.expect("a parse happened");
                assert!(got.iter().all(|(c, _)| k5_entry(c)), "{file} add={add}: {got:?}");
                parsed.push((file, add));
            } else {
                assert_eq!(shard.outcome.status, Status::Diagnosed, "{file} add={add}");
            }
        }
    }
    assert_eq!(
        parsed,
        [
            ("q2_alias", false),
            ("q2_alias", true),
            ("q2_implicit_guide", false),
            ("q2_spec_exprs_34", false),
            ("q2_spec_exprs_34", true),
        ]
    );
}

const SLD1_Q2_ALIAS: &str = r"// Re-check d, Q2: CTAD through an alias template only. The guide's
// explicit(bool) decides copy-init CTAD: with ADD it is explicit (G<a::X>
// from the implicit guide), without it G<long> (the user guide wins).
namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
#ifdef ADD
namespace a { constexpr bool operator==(X, X) { return false; } }
#define WANT false
#else
#define WANT true
#endif
template <class U, class V> constexpr bool same = false;
template <class U> constexpr bool same<U, U> = true;
template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
template <class U> explicit(!(U{} == U{})) G(U) -> G<long>;
template <class T> using GA = G<T>;
GA gal = a::X{};
static_assert(same<decltype(gal), G<long>> == WANT);
";

const SLD1_Q2_IMPLICIT: &str = r"// Re-check d, Q2: copy-initialisation CTAD through the implicit guide of a
// conditionally explicit constructor. The guide's explicit is the
// constructor's. With ADD it is explicit and the program is ill-formed
// (no viable guide for copy-init), so ADL decides the deduction.
namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
#ifdef ADD
namespace a { constexpr bool operator==(X, X) { return false; } }
#endif
template <class U, class V> constexpr bool same = false;
template <class U> constexpr bool same<U, U> = true;
template <class T> struct H { constexpr explicit(!(T{} == T{})) H(T) {} };
H h = a::X{};
static_assert(same<decltype(h), H<a::X>>);
template <class T> struct H2 { template <class U> constexpr explicit(!(U{} == U{})) H2(T, U) {} };
H2 h2 = {1, a::X{}};
static_assert(same<decltype(h2), H2<int>>);
";

const SLD1_Q2_LINE34: &str = r"namespace a { struct X {}; }
template <class T> constexpr bool operator==(const T&, const T&) { return true; }
#ifdef ADD
namespace a { constexpr bool operator==(X, X) { return false; } }
#define WANT false
#else
#define WANT true
#endif
template <class U, class V> constexpr bool same = false;
template <class U> constexpr bool same<U, U> = true;
// q2f: CTAD through an alias template, with an explicit deduction guide
template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
template <class U> explicit(!(U{} == U{})) G(U) -> G<long>;
template <class T> using GA = G<T>;
GA gal = a::X{};
static_assert(same<decltype(gal), G<long>> == WANT);
";

/// WP-191 fix round 4 SF-d2: the K5 entry (then `emit_explicit_spec_no_row`,
/// deleted by WP-218 fix round 1) finds a specialization's pattern through `instantiated_from` alone. Kiln sets
/// an implicit function specialization's `SpecInfo::from` to the pattern
/// as it creates it, whether or not its definition is instantiated, so for
/// every shape here (a constructor template declared only, defined, used;
/// a conversion function template declared only or named by address; a
/// deduction guide; a member template of a class template specialization,
/// declared only, defined out of line, in a member class template;
/// explicit instantiation definitions and declarations) the pattern
/// holding the `explicit(expr)` is one `instantiated_from` step away, and
/// each specialization fails closed. The `spec_info` fallback to the
/// template's pattern reached none of them and is gone. From the pin
/// `76435783a` (Kiln WP-3794) Kiln records the specialization's rows, and
/// the entries are `unwalked-spec-row` keyed on the same specialization
/// (WP-218); the pattern is still one `instantiated_from` step away.
#[test]
fn wp191_fr4_sfd2_explicit_pattern_by_instantiated_from() {
    for add in [false, true] {
        let src = format!("{}{SLD1_PRE}{SFD2_SRC}", if add { "#define ADD\n" } else { "" });
        let name = if add { "wp191_fr4_sfd2_add" } else { "wp191_fr4_sfd2" };
        with_unit(name, &src, |u| {
            let ast = u.ast();
            let all = operator_exprs(u);
            let mut shapes = 0;
            for (i, line) in src.lines().enumerate() {
                let Some(at) = line.find("U{} == U{}") else { continue };
                shapes += 1;
                let o = src.lines().take(i).map(|l| l.len() + 1).sum::<usize>() + at + 4;
                let p2: Vec<_> = all
                    .iter()
                    .filter(|e| {
                        e.spec.is_some()
                            && off(u, e.op_range.lo) == o
                            && matches!(e.callee, OperatorCallee::Unknown(c) if k5_entry(c))
                    })
                    .collect();
                assert!(!p2.is_empty(), "add={add} {line}: {all:#?}");
                for e in p2 {
                    let spec = e.spec.unwrap();
                    let pat = ast.instantiated_from(spec).expect("a pattern");
                    assert!(ast.decls.cold.explicit_expr.get(pat).is_some(), "add={add} {line}");
                }
            }
            assert_eq!(shapes, 12, "add={add}");
        });
    }
}

const SFD2_SRC: &str = r"struct E1 { template <class U> explicit(!(U{} == U{})) E1(U); };
bool e1 = __is_convertible(a::X, E1);
struct E2 { template <class U> explicit(!(U{} == U{})) E2(U) {} };
bool e2 = __is_convertible(a::X, E2);
struct E3 { template <class U> constexpr explicit(!(U{} == U{})) E3(U) {} };
constexpr E3 e3{a::X{}};
struct CV1 { template <class U> explicit(!(U{} == U{})) operator U() const; };
bool cv1 = __is_convertible(CV1, a::X);
template <class T> struct G { constexpr G(T) {} template <class U> constexpr G(U) {} };
template <class U> explicit(!(U{} == U{})) G(U) -> G<long>;
G g5 = a::X{};
template <class T> struct O { template <class U> explicit(!(U{} == U{})) O(U); };
bool o6 = __is_convertible(a::X, O<int>);
template <class T> struct O2 { template <class U> explicit(!(U{} == U{})) O2(U); };
template <class T> template <class U> O2<T>::O2(U) {}
bool o7 = __is_convertible(a::X, O2<int>);
template <class T> struct N1 { template <class V> struct N { template <class U> explicit(!(U{} == U{})) N(U); }; };
bool n8 = __is_convertible(a::X, N1<int>::N<int>);
struct E9 { template <class U> constexpr explicit(!(U{} == U{})) E9(U) {} };
template E9::E9(a::X);
struct E10 { template <class U> constexpr explicit(!(U{} == U{})) E10(U) {} };
extern template E10::E10(a::X);
struct CV11 { template <class U> explicit(!(U{} == U{})) operator U() const { return U{}; } };
auto p11 = &CV11::operator a::X;
template <class T> struct E12 { template <class U> constexpr explicit(!(U{} == U{})) E12(U) {} };
template struct E12<a::X>;
template E12<a::X>::E12(a::X);
";

/// WP-218 (Kiln WP-3794, K-e1 fixed): an explicit specialization of a
/// constructor or conversion function template whose template has a
/// value- or type-dependent explicit-specifier keeps the template's
/// explicit-specifier evaluated with the specialization's arguments, as
/// clang does. Until the pin `76435783a` Kiln read each as not explicit
/// and Slip refused the unit (`dependent_explicit_specializations`,
/// `k6_tu_refused`, removed). The `static_assert`s are clang 19's answers
/// (compiled and run, `.build/impl-pin140/clang/sld/t_sle1.cpp`, with and
/// without `-DADD`; first `.build/review-191/e/clang/e2`, `k2`, `k3`):
/// with `ADD`, `S`, `M<int>` and the conversion are explicit for `a::X`;
/// `S2` is always explicit. Kiln parses the unit cleanly, and no operator
/// entry is `Unknown` but the K5 entries of the implicit specializations
/// (fail-closed; `unwalked-spec-row` since WP-218). A specifier dependent only on the
/// enclosing class template's arguments (`T<true>`, `T3<long>`) is read
/// as clang does too (`.build/impl-191-fr5/clang/ke1_outer.cpp`).
#[test]
fn wp218_ke1_explicit_specializations_as_clang() {
    for add in [false, true] {
        let src = format!("{}{SLD1_PRE}{SLE1_SRC}", if add { "#define ADD\n" } else { "" });
        let name = if add { "wp218_ke1_add" } else { "wp218_ke1" };
        with_unit(name, &src, |u| {
            let got = unknown_entries(u);
            assert!(got.iter().all(|(c, _)| k5_entry(c)), "add={add}: {got:?}");
        });
    }
    with_unit("wp218_ke1_literal", SLE1_LITERAL, |u| {
        assert_eq!(unknown_entries(u), []);
    });
}

const SLE1_SRC: &str = r"struct S { template <class U> constexpr explicit(!(U{} == U{})) S(U) {} };
template <> constexpr S::S(a::X) {} // K-e1 ==
constexpr bool vconv = __is_convertible(a::X, S);
static_assert(vconv == WANT);
template <class T> struct M { template <class U> constexpr explicit(!(U{} == U{})) M(U) {} };
template <> template <> constexpr M<int>::M(a::X) {} // K-e1 M
static_assert(__is_convertible(a::X, M<int>) == WANT);
template <class T> struct M2 { template <class U> constexpr explicit(!(U{} == U{})) M2(U) {} };
constexpr bool vconvm2 = __is_convertible(a::X, M2<int>);
static_assert(vconvm2 == WANT);
struct S2 { template <class U> constexpr explicit(sizeof(U) > 0) S2(U) {} };
template <> constexpr S2::S2(a::X) {} // K-e1 S2
static_assert(!__is_convertible(a::X, S2));
struct C { template <class U> constexpr explicit(!(U{} == U{})) operator U() const { return U{}; } };
template <> constexpr C::operator a::X() const { return a::X{}; } // K-e1 ==
static_assert(__is_convertible(C, a::X) == WANT);
";

const SLE1_LITERAL: &str = r"namespace a { struct X {}; }
struct S { template <class U> constexpr explicit(true) S(U) {} };
template <> constexpr S::S(a::X) {}
struct K { template <class U> constexpr explicit(sizeof(int) > 0) K(U) {} };
template <> constexpr K::K(a::X) {}
struct F { template <class U> constexpr explicit(false) operator U() const { return U{}; } };
template <> constexpr F::operator a::X() const { return a::X{}; }
template <class T> struct V { template <class U> constexpr explicit(!(U{} == U{})) V(U) {} };
template <bool B> struct T { template <class U> constexpr explicit(B) T(U) {} };
template <> template <> constexpr T<true>::T(a::X) {}
template <class V> struct T3 { template <class U> constexpr explicit(sizeof(V) > 1) T3(U) {} };
template <> template <> constexpr T3<long>::T3(a::X) {}
static_assert(!__is_convertible(a::X, S));
static_assert(!__is_convertible(a::X, T<true>));
static_assert(!__is_convertible(a::X, T3<long>));
";

/// WP-191 fix round 5 SF-e1: a subscript with a braced-init-list index
/// (`m[{a, b}]`, `llvm/Support/CFGUpdate.h:80`) is a type-dependent
/// `CXXOperatorCallExpr` in a template; the walk reads it as a dependent
/// subscript (never a debug-build panic): `Dependent` in the pattern and
/// in a generic lambda still dependent under `f7<int>`, and the member
/// `operator[]` under each specialization that resolves it. No entry is
/// `Unknown`. Clang 19 accepts the unit
/// (`.build/impl-191-fr5/clang/sfe1_variants.cpp`).
#[test]
fn wp191_fr5_sfe1_braced_subscript_is_dependent() {
    with_unit("wp191_fr5_sfe1", SFE1_SRC, |u| {
        let all = operator_exprs(u);
        assert!(all.iter().all(|e| !matches!(e.callee, OperatorCallee::Unknown(_))), "{all:#?}");
        let brackets: Vec<usize> = SFE1_SRC.match_indices("[{").map(|(i, _)| i).collect();
        assert_eq!(brackets.len(), 6);
        for b in brackets {
            let at: Vec<&OperatorExpr> =
                all.iter().filter(|e| off(u, e.op_range.lo) == b).collect();
            assert!(
                at.iter().any(|e| e.spec.is_none()
                    && e.kind == OperatorKind::Subscript
                    && e.callee == OperatorCallee::Dependent),
                "{b}: {at:#?}"
            );
            assert!(
                at.iter().any(
                    |e| e.spec.is_some() && matches!(e.callee, OperatorCallee::Function { .. })
                ),
                "{b}: {at:#?}"
            );
        }
    });
}

const SFE1_SRC: &str = r"template <class A, class B> struct Pr { A a; B b; };
template <class K, class V> struct M { V &operator[](const K &); M &operator=(const K &); M &operator+=(const K &); V operator()(const K &); };
template <class T> void f1(T a, T b) { M<Pr<T, T>, int> m; m[{a, b}] += 1; }
template <class T> void f2(T a, T b) { M<Pr<T, T>, int> m; m = {a, b}; }
template <class T> void f3(T a, T b) { M<Pr<T, T>, int> m; m += {a, b}; }
template <class T> void f4(T a, T b) { M<Pr<T, T>, int> m; m({a, b}); }
template <class T> void f5(T a, T b) { M<Pr<T, T>, int> m; m[{}] = m[{a, b}]; }
template <class T> void f6(T &m, int a) { m[{a, a}] += 1; }
template <class T> struct C { M<Pr<T, T>, int> m; int g(T a) { return m[{a, a}]; } };
template <class T> void f7(T a) { auto l = [&](auto x) { M<Pr<T, decltype(x)>, int> m; return m[{a, x}]; }; l(1); }
void use() { f1(1, 2); f2(1, 2); f3(1, 2); f4(1, 2); f5(1, 2); M<Pr<int, int>, int> mm; f6(mm, 1); C<int>{}.g(1); f7(1); }
";

/// WP-191 fix round 2 N-2: every `Dependent` entry's `op_range` is its
/// operator token: a call rebuilt in an instantiated generic lambda (whose
/// `loc` is `begin_loc(callee)`) gives the `(`, and a dependent member
/// access gives its `->`, not the member name.
#[test]
fn wp191_fr2_n2_dependent_op_ranges() {
    let src = r"
namespace lib { struct A { bool operator==(const A&) const { return true; } }; }
template <class T> bool f(T t) {
  auto g = [](auto x) { return [](auto y) { return y == y; }(x); };
  auto h = [](auto z) { return (z)(1); };
  (void)h;
  return g(t);
}
bool b = f(lib::A{});
template <class P> int m(P p) { return p->size; }
";
    with_unit("wp191_fr2_n2_dependent_op_ranges", src, |u| {
        let all = operator_exprs(u);
        let deps: Vec<_> = all.iter().filter(|o| o.callee == OperatorCallee::Dependent).collect();
        let p2_calls: Vec<_> =
            deps.iter().filter(|o| o.spec.is_some() && o.kind == OperatorKind::Call).collect();
        assert!(!p2_calls.is_empty(), "Phase 2 Dependent calls: {all:#?}");
        for o in deps.iter().filter(|o| o.kind == OperatorKind::Call) {
            assert_eq!(span_text(u, src, o.op_range), "(", "{o:#?}");
        }
        let arrows: Vec<_> = deps.iter().filter(|o| o.kind == OperatorKind::Arrow).collect();
        assert_eq!(arrows.len(), 1, "{deps:#?}");
        assert_eq!(span_text(u, src, arrows[0].op_range), "->");
    });
}

/// WP-218, ledger row 78 (was 42; deleted at WP-231's merge round): a guide's condition that becomes
/// non-dependent while Kiln synthesizes an alias template's guide from it.
/// Until Kiln WP-4189 it recorded no `SpecRef` row (`written_spec_key()`
/// was `None` under the `BuildingDeductionGuides` frame) and no main row:
/// the ADL lookup of `lib::operator==` that decides the alias guide's
/// explicitness was recorded nowhere, and `operator_exprs` had no entry
/// for it (open). Since WP-4189 (pin `7454308ac`, WP-270) a deduction-guide
/// transform without a guide specialization records its resolved alias
/// lookups on the written alias template `GA2` (Kiln `spec/ast.md`
/// §18.9.2): the walk does not reach that row, so besides the pattern's
/// entry `operator_exprs` has one fail-closed `Unknown(unwalked-spec-row)`
/// entry for it. Clang 19 accepts the source
/// (`.build/impl-pin140/clang/k5alias/t.cpp`).
#[test]
fn wp218_k5_alias_guide_condition_made_non_dependent_fails_closed() {
    let src = r"namespace lib { struct A {}; constexpr bool operator==(A, A) { return false; } }
template <class U, class V> struct G2 { constexpr G2(U, V) {} };
template <class U, class V> explicit(V{} == V{}) G2(U, V) -> G2<U, V>;
template <class U> using GA2 = G2<U, lib::A>;
GA2 g1(1, lib::A{});
static_assert(__is_same(decltype(g1), G2<int, lib::A>));
GA2 g2 = {1, lib::A{}};
static_assert(__is_same(decltype(g2), G2<int, lib::A>));
";
    with_unit("wp218_k5_alias_guide", src, |u| {
        assert_eq!(
            unknown_entries(u),
            [(CAUSE_UNWALKED_SPEC_ROW, "==".to_owned())],
            "Kiln WP-4189's row on the alias template, fail-closed"
        );
        let o = src.find("V{} == V{}").unwrap() + "V{} ".len();
        let at: Vec<_> =
            operator_exprs(u).into_iter().filter(|e| off(u, e.op_range.lo) == o).collect();
        assert_eq!(at.len(), 2, "the pattern's entry and the row's: {at:#?}");
        assert!(at[0].spec.is_none() && at[0].callee == OperatorCallee::Dependent, "{at:#?}");
        assert!(
            at[1].spec.is_some()
                && at[1].callee == OperatorCallee::Unknown(CAUSE_UNWALKED_SPEC_ROW),
            "{at:#?}"
        );
    });
}

/// WP-218 (Kiln WP-3794, K-f1 fixed outside class templates; ledger row 4
/// retired): an in-class explicit specialization of a constructor
/// template of a non-template class whose explicit-specifier is dependent
/// (CWG727) is a specialization of the template and keeps its evaluated
/// `explicit`, as clang 19 does (in a class template it does not: WP-218
/// fix round 1, ledger row 79); and an
/// in-class specialization of a static member function template is chosen
/// for `int`. Until the pin `76435783a` Kiln made the constructor a plain
/// one and failed the first `static_assert` (`.build/review-191/f/pairs/
/// kf1_cwg727`; re-probed in `.build/impl-pin140/reprobe/kf1_pair.cpp`,
/// clang and Kiln both accept). `with_unit` asserts a clean parse.
#[test]
fn wp218_kf1_in_class_explicit_specialization_as_clang() {
    let src = r"struct S { template <class U> explicit(sizeof(U) > 0) S(U); template <> S(int); };
static_assert(!__is_convertible(int, S));
struct T {
  template <class U> static constexpr int g(U) { return 1; }
  template <> constexpr int g<int>(int) { return 2; }
};
static_assert(T::g<int>(0) == 2);
static_assert(T::g(0) == 2);
";
    with_unit("wp218_kf1", src, |u| {
        assert_eq!(unknown_entries(u), []);
    });
}

/// Every entry whose operator token starts at each `==` of `src`.
fn at_each_eq(u: &Unit<'_>, src: &str) -> Vec<(usize, Vec<String>)> {
    let ops = operator_exprs(u);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = src[from..].find("==") {
        let o = from + i;
        let v: Vec<String> = ops
            .iter()
            .filter(|e| off(u, e.op_range.lo) == o)
            .map(|e| {
                let c = match &e.callee {
                    OperatorCallee::Dependent => "dep".to_owned(),
                    OperatorCallee::Unknown(c) => (*c).to_owned(),
                    other => {
                        let d = format!("{other:?}");
                        if d.contains("how: Adl") { "adl".to_owned() } else { d }
                    }
                };
                format!("{}{c}", if e.spec.is_some() { "spec:" } else { "" })
            })
            .collect();
        out.push((o, v));
        from = o + 2;
    }
    out
}

/// WP-218 review Q4 (probe landed in fix round 1): an ADL-found
/// `operator==` in `explicit(...)` on a constructor, a conversion function
/// and a deduction guide, non-dependent and dependent, is walked exactly
/// once (once per specialization): the build adaptation that drops
/// `explicit(expr)` from `decl_written_exprs` in `visit_decl` (Kiln
/// WP-3784) leaves it to the Phase 1 walk alone.
#[test]
fn wp218_fr1_explicit_operator_walked_once() {
    let src = r"namespace lib { struct A {}; constexpr bool operator==(A, A) { return false; } }
struct C1 { explicit(lib::A{} == lib::A{}) C1(int) {} };
struct C2 { explicit(lib::A{} == lib::A{}) operator int() const { return 0; } };
template <class T> struct G { G(T) {} };
explicit(lib::A{} == lib::A{}) G(long) -> G<int>;
template <class T> struct D1 { explicit(T{} == T{}) D1(int) {} };
D1<lib::A> d1(1);
template <class T> struct D2 { explicit(T{} == T{}) operator int() const { return 0; } };
int d2 = D2<lib::A>{};
template <class U> struct H { H(U) {} };
template <class U> explicit(U{} == U{}) H(U) -> H<U>;
H h = lib::A{};
struct C3 { template <class U> explicit(U{} == U{}) C3(U) {} };
C3 c3 = lib::A{};
";
    with_unit("wp218_fr1_once", src, |u| {
        let got = at_each_eq(u, src);
        let want: Vec<(usize, Vec<&str>)> = vec![
            (52, vec![]),
            (111, vec!["adl"]),
            (168, vec!["adl"]),
            (278, vec!["adl"]),
            (354, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (438, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (580, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (662, vec!["dep", "spec:operator/unwalked-spec-row"]),
        ];
        let want: Vec<(usize, Vec<String>)> = want
            .into_iter()
            .map(|(o, v)| (o, v.into_iter().map(str::to_owned).collect()))
            .collect();
        // Every non-dependent `explicit(...)` `==` has exactly one ADL
        // entry; each dependent one its pattern entry and one fail-closed
        // spec entry.
        assert_eq!(got, want, "unknown {:#?}", unknown_entries(u));
    });
}

/// WP-218 review (probe landed in fix round 1): ledger row 78's
/// same-result variant (the alias guide's `==` at 320: its pattern entry,
/// and since Kiln WP-4189 (WP-270) a fail-closed entry for the row Kiln
/// records on the written alias template; before it, no row, open in
/// `operator_exprs`) and K-f1 in a class
/// template (ledger row 79; 482: the dependent `==` of the constructor
/// template's `explicit` fails closed on its specialization). Since Kiln
/// WP-3861 (#1028, pin `647e2d61f`, WP-241) the in-class specialization
/// `template <> W(lib::A)` keeps the template's explicit-specifier, so 482
/// has a spec row for it as well as for `W<int>`'s: both fail closed.
#[test]
fn wp218_fr1_r78_and_kf1_class_template_entries() {
    let src = r"namespace lib {
struct A {};
template <class T> constexpr int pick(T) { return 1; }
template <class T> constexpr bool operator==(T, T) { return pick(T{}) == 2; }
constexpr bool operator==(A, A) { return false; }
}
template <class U, class V> struct G2 { constexpr G2(U, V) {} };
template <class U, class V> explicit(V{} == V{}) G2(U, V) -> G2<U, V>;
template <class U> using GA2 = G2<U, lib::A>;
GA2 g2 = {1, lib::A{}};
template <class T> struct W { template <class U> explicit(U{} == U{}) W(U) {} template <> W(lib::A) {} };
int f(W<int>);
int f(...);
int v = f(lib::A{});
";
    with_unit("wp218_fr1_r78", src, |u| {
        let got = at_each_eq(u, src);
        let want: Vec<(usize, Vec<&str>)> = vec![
            (126, vec![]),
            (154, vec!["dep"]),
            (185, vec![]),
            (320, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (
                482,
                vec!["dep", "spec:operator/unwalked-spec-row", "spec:operator/unwalked-spec-row"],
            ),
        ];
        let want: Vec<(usize, Vec<String>)> = want
            .into_iter()
            .map(|(o, v)| (o, v.into_iter().map(str::to_owned).collect()))
            .collect();
        assert_eq!(got, want, "unknown {:#?}", unknown_entries(u));
    });
}

/// WP-218 review Q6 and fix round 1 SF-3 (probe landed): the shapes where
/// the deleted `emit_explicit_spec_no_row` might have fired (explicit
/// specializations, the K-e1 shapes; a member specialization of a class
/// template specialization; a conversion function; alias guides whose
/// condition stays dependent) all get a Kiln row and fail closed as
/// `unwalked-spec-row`.
#[test]
fn wp218_fr1_explicit_spec_shapes_all_have_rows() {
    let src = r"namespace lib { struct A {}; constexpr bool operator==(A, A) { return false; } }
struct E { template <class U> explicit(U{} == U{}) E(U) {} };
template <> E::E(lib::A) {}
template <class T> struct M { template <class U> explicit(U{} == U{}) M(U) {} };
template <> template <> M<char>::M(lib::A) {}
struct C { template <class U> explicit(U{} == U{}) operator U() const { return U{}; } };
template <> C::operator lib::A() const { return {}; }
template <class U, class V> struct G3 { constexpr G3(U, V) {} };
template <class U, class V> explicit(U{} == U{}) G3(U, V) -> G3<U, V>;
template <class U> using GA3 = G3<U, int>;
GA3 g3 = {lib::A{}, 1};
template <class T> struct I { template <class U> explicit(U{} == U{}) I(U, T) {} };
template <class V> using IA = I<V>;
IA ia = {lib::A{}, lib::A{}};
";
    with_unit("wp218_fr1_esnr", src, |u| {
        let got = at_each_eq(u, src);
        let want: Vec<(usize, Vec<&str>)> = vec![
            (52, vec![]),
            (124, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (233, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (341, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (547, vec!["dep", "spec:operator/unwalked-spec-row"]),
            (
                706,
                vec!["dep", "spec:operator/unwalked-spec-row", "spec:operator/unwalked-spec-row"],
            ),
        ];
        let want: Vec<(usize, Vec<String>)> = want
            .into_iter()
            .map(|(o, v)| (o, v.into_iter().map(str::to_owned).collect()))
            .collect();
        assert_eq!(got, want, "unknown {:#?}", unknown_entries(u));
    });
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
