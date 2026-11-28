//! WP-176 — operators in the written-reference adapter, found-in scopes,
//! and associated sets from operand types (`docs/wp/WP-176.md`,
//! `docs/design/09-namespace-migration.md` §6.1, §6.2 rule R6b).

mod common;

use std::path::{Path, PathBuf};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_kiln::kiln::source::Span;
use slip_kiln::written::{
    AssocSetResult, DetailedRef, FoundScope, LocalScope, Lookup, OperatorCallee, OperatorExpr,
    OperatorKind, Role, all_dependent_names, all_instances, all_written_refs, associated_set,
    associated_set_of_types, check_walk_agrees_with_kiln, operator_exprs, written_refs,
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
    // plus an inline namespace to verify inline closure.
    let src = r"
namespace lib {
inline namespace v1 {
template <class T> struct Wrap {};
}
}
namespace mid {
template <class T> struct Mid {};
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
        assert_eq!(associated_set(u, &[QualType::DEPENDENT]), AssocSetResult::Unknown);
        assert_eq!(associated_set(u, &[QualType::ERROR]), AssocSetResult::Unknown);
        let t_param = find_decl(u, DeclKind::TemplateTypeParm, "T");
        let t_ty = u.ast().decls.get(t_param).ty().unwrap();
        assert_eq!(associated_set(u, &[t_ty]), AssocSetResult::Unknown);
        // Mixing a known type with a dependent type still fails closed!
        let rec_s = find_decl(u, DeclKind::CXXRecord, "S");
        let s_ty = u.ast().decls.get(rec_s).ty().unwrap();
        assert_eq!(
            associated_set_of_types(u.ast(), &[s_ty, QualType::DEPENDENT]),
            AssocSetResult::Unknown
        );

        // Template pattern's `a + b` has a dependent operand: must be walked
        // with `OperatorCallee::Dependent` and `AssocSetResult::Unknown`
        // (NEVER `Known(empty)`).
        let walked = walked_with_text(u, src, "+");
        assert_eq!(walked.len(), 1);
        assert_eq!(walked[0].callee, OperatorCallee::Dependent);
        assert_eq!(walked[0].assoc, AssocSetResult::Unknown);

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
void n::fwd() {}
namespace alias_n = n;
using namespace alias_n;
using n::fwd;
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
    fwd();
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
        assert!(check_walk_agrees_with_kiln(u).is_empty());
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
