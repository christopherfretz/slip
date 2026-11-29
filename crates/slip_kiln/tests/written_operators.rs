//! WP-176 — operators in the written-reference adapter, found-in scopes,
//! and associated sets from operand types (`docs/wp/WP-176.md`,
//! `docs/design/09-namespace-migration.md` §6.1, §6.2 rule R6b).

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::OverloadedOperator as OO;
use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_kiln::kiln::source::{Loc, Span};
use slip_kiln::written::{
    AssocSet, AssocSetResult, AssocUnknown, DetailedRef, FoundScope, LocalScope, Lookup,
    OperatorCallee, OperatorExpr, OperatorKind, Role, all_dependent_names, all_instances,
    all_written_refs, associated_set, associated_set_of_types, operator_exprs, written_refs,
};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn tree(name: &str) -> PathBuf {
    let dir = common::work_root().join("written_operators").join(name);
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
/// (`operator_exprs` and `all_written_refs`).
fn check_walk_agrees_with_kiln(unit: &Unit<'_>) -> Vec<String> {
    let walked = operator_exprs(unit);
    let refs = all_written_refs(unit);
    let ast = unit.ast();
    let mut mismatches = Vec::new();

    let mut kiln_by_lo: HashMap<Loc, Vec<&DetailedRef>> = HashMap::new();
    let mut kiln_ops: Vec<&DetailedRef> = Vec::new();
    for r in &refs {
        if r.role == Role::Operator {
            kiln_ops.push(r);
            kiln_by_lo.entry(r.name.lo).or_default().push(r);
        }
    }

    let mut walked_by_lo: HashMap<Loc, Vec<&OperatorExpr>> = HashMap::new();
    for op in &walked {
        match op.callee {
            OperatorCallee::Function {
                decl,
                how,
                using_directive,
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
                            && r.using_directive == using_directive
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

    mismatches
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
        let ns_n = find_ns(u, "n");
        let rec_s = find_decl(u, DeclKind::CXXRecord, "S");

        // Existing `written_refs` still leaves out `Role::Operator`.
        assert!(!written_refs(u).iter().any(|r| r.role == Role::Operator));

        let rows = op_refs_with_text(u, src, "+");
        assert_eq!(rows.len(), 1, "expected 1 Role::Operator row for `+`");
        let r = &rows[0];
        assert_eq!(r.how, Lookup::Member);
        assert_eq!(r.found_in, FoundScope::Local(LocalScope::ClassOrBase));
        assert!(r.using_directive.is_none());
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
                using_directive: None,
                found_in: FoundScope::Local(LocalScope::ClassOrBase),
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
                using_directive: None,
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
            assert!(op.assoc.as_known().is_some_and(|a| a.namespaces.contains(&ns_n)));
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
        assert!(r.using_directive.is_some(), "found through `using namespace lit`");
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
        assert!(walked[0].assoc.as_known().is_some_and(|a| a.namespaces.contains(&ns_cor)));

        assert_eq!(walked[1].kind, OperatorKind::Coawait);
        assert_eq!(walked[1].callee, OperatorCallee::Builtin);
        assert!(walked[1].assoc.as_known().is_some_and(|a| a.namespaces.contains(&ns_cor)));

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
        let udir = rx.using_directive.expect("`b::x` was found through `using namespace a`");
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
        let set_adl = r_adl.adl.as_ref().expect("Adl ref has associated set");
        assert!(set_adl.namespaces.contains(&ns_n));
        assert!(set_adl.classes.contains(&rec_s));

        let r_both = refs
            .iter()
            .find(|r| r.role == Role::Expr && span_text(u, src, r.name) == "both_fn")
            .unwrap();
        assert_eq!(r_both.how, Lookup::Both);
        let set_both = r_both.adl.as_ref().expect("Both ref has associated set");
        assert!(set_both.namespaces.contains(&ns_n));
        assert!(set_both.classes.contains(&rec_s));
    });
}

#[test]
fn found_in_all_roles_covered() {
    // Exercises all 17 RefRole variants (Expr, Type, Nns, Base, MemInit,
    // Template, Member, Concept, Elaborated, Redecl, SpecTarget, UsingDecl,
    // UsingDirective, NamespaceAlias, Designator, Operator, UdSuffix) to
    // verify Kiln gives a referent/found-in scope for every role (WP-176 STOP).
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
    assert!(find_role(Role::UdSuffix, "_u").using_directive.is_some());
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

        // 3. Operator walk `i - o`, `o - i`, `i * o`, `o * i`: all four have `base_ns` and `B`.
        for tok in ["-", "*"] {
            let ops = walked_with_text(u, src, tok);
            assert_eq!(ops.len(), 2);
            for op in &ops {
                let assoc = op.assoc.as_known().expect("known assoc for op");
                assert!(assoc.namespaces.contains(&base_ns), "`{tok}` op missing base_ns");
                assert!(assoc.classes.contains(&rec_b));
            }
            assert_eq!(
                sorted_assoc(ops[0].assoc.as_known().unwrap()),
                sorted_assoc(ops[1].assoc.as_known().unwrap())
            );
        }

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
#[ignore = "needs: Kiln WP-3722 (WP-191)"]
fn op_using_directive_in_class_with_member_op_kiln_3722() {
    // WA3 (Kiln WP-3722): inside `Y::f` of a class declaring a member
    // `operator+`, with `using namespace D;`, `X::e1 + X::e1` resolves to
    // `D::operator+` through `using namespace D;`. At Kiln pin `040bc36bf`,
    // Kiln leaves `using_directive == None`; fixed at WP-191's pin `fd3b10ed0`
    // (WP-191 un-ignores this test).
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
        let udir = rows[0]
            .using_directive
            .expect("Kiln WP-3722: `X::e1 + X::e1` inside `Y::f` must record `using namespace D`");
        assert_eq!(u.ast().using_target(udir), Some(ns_d));

        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        assert!(matches!(
            walked[0].callee,
            OperatorCallee::Function { using_directive: Some(d), .. } if d == udir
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
    // memoisation and set deduplication, `associated_set` finishes in < 1 ms.
    use std::fmt::Write as _;
    use std::time::Instant;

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
        let t0 = Instant::now();
        let res = associated_set(u, &[t]);
        let dt = t0.elapsed();
        eprintln!("associated_set(F25) took {:.6}s", dt.as_secs_f64());
        let set = res.as_known().expect("F25 (depth 50 <= 64) must succeed");
        assert_eq!(set.namespaces, vec![ns_leaf]);
        assert_eq!(set.classes, vec![rec_l]);
        assert!(set.enums.is_empty());
        assert!(
            dt.as_secs_f64() < 0.5,
            "nested function type F25 took {:.4}s (memoisation regression)",
            dt.as_secs_f64()
        );
    });
}

// ===========================================================================
// Fix Round 2: NW1 (WP-3730), SF-A (M8, M3), SF-B (M7), N-e (WP-3722 ns-scope)
// ===========================================================================

#[test]
#[ignore = "needs: Kiln WP-3730 (pin bump)"]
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
            if let Some(s) = &r.adl {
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
namespace w { template <class T> struct W { int y; }; }
int outer_ns::Outer::* pm = nullptr;
int outer_ns::Outer::Inner::* pim = nullptr;
void (outer_ns::Outer::* pmf)(outer_ns::Outer::Inner) = nullptr;
int w::W<a::X>::* pw = nullptr;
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
#[ignore = "needs: Kiln WP-3722 (WP-191)"]
fn op_using_directive_namespace_scope_in_class_with_member_op_kiln_3722() {
    // N-e (Kiln WP-3722): namespace-scope `using namespace D;` visible inside
    // a member function of a class declaring a member `operator+`, where
    // `X::e1 + X::e1` resolves to `D::operator+` through the namespace-scope
    // using-directive. At Kiln pin `040bc36bf`, Kiln leaves
    // `using_directive == None`; fixed at WP-191's pin `fd3b10ed0`.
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
        let udir = rows[0].using_directive.expect(
            "Kiln WP-3722: `X::e1 + X::e1` inside `U::Y::f` must record namespace-scope `using namespace D`",
        );
        assert_eq!(u.ast().using_target(udir), Some(ns_d));

        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        assert!(matches!(
            walked[0].callee,
            OperatorCallee::Function { using_directive: Some(d), .. } if d == udir
        ));
    });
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
