//! Review probe (WP-478, attack 9): shapes with zero diagnostics where
//! Kiln may keep error-marked expressions. For each, report the errors,
//! the error/recovery expressions in the arena, how many Kiln reaches,
//! and whether an untouched function's tree is indeterminate.
use super::*;
use slip_kiln::kiln::ast::expr::ExprDeps;

const SHAPES: &[(&str, &str)] = &[
    (
        "requires_expr_false_in_body",
        "template<class T> int r(T x){ if constexpr (requires { x.foo(); }) return 1; else return 0; } int use(){ return r(1); }",
    ),
    (
        "concept_specialisation_false",
        "template<class T> concept HasFoo = requires(T t){ t.foo(); }; static_assert(!HasFoo<int>); int use(){ return HasFoo<int> ? 1 : 0; }",
    ),
    (
        "constraint_failed_overload",
        "template<class T> requires requires(T t){ t.foo(); } int g(T); int g(...); int use(){ return g(1); }",
    ),
    (
        "lambda_in_failed_trial",
        "template<class T> auto t(T x) -> decltype([]{ return 0; }(), x.foo()); int t(...); int use(){ return t(1); }",
    ),
    (
        "error_type_through_specialisation",
        "template<bool B, class T=void> struct en {}; template<class T> struct en<true,T>{ using type=T; }; template<class T> typename en<sizeof(T)==1>::type z(T); int z(...); int use(){ return z(1); }",
    ),
    (
        "type_trait_probe",
        "template<class T, class = void> struct has : decltype(false ? true : false, (void)0, nullptr) {}; template<class T> struct hasf { template<class U> static auto f(int) -> decltype(U().foo(), char()); template<class U> static long f(...); static const bool v = sizeof(f<T>(0)) == 1; }; int use(){ return hasf<int>::v; }",
    ),
    ("real_recovery_in_body", "int use(int x) { return x.no_such_method(); }"),
];

#[test]
fn zz_review478_reachable_error_shapes() {
    let mut rows = Vec::new();
    on_walk_stack(|| {
        for (name, src) in SHAPES {
            let source = format!("{src}\nint untouched() {{ return 1; }}\n");
            let files = [("main.cpp", source.as_str())];
            let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
            parse_with_tables(&snippet, &Extra::default(), |p| {
                let live = p.ast.reachable_exprs();
                let (mut raw, mut reach) = (0, 0);
                for i in 1..=p.ast.exprs.len() {
                    let n = p.ast.exprs.get(ExprId::new(i as u32));
                    if n.deps().contains(ExprDeps::ERROR) || n.kind() == ExprKind::RecoveryExpr {
                        raw += 1;
                        if live[i] {
                            reach += 1;
                        }
                    }
                }
                let indeterminate = with_ctx(p, |ctx| {
                    ctx.entity_tree(find_fn(p.ast, "untouched")).cause.is_some()
                });
                rows.push(format!(
                    "{name}: errors={} error_exprs={raw} reachable={reach} untouched_indeterminate={indeterminate}",
                    p.errors
                ));
                // The guard: a reachable error expression must make the tree indeterminate.
                if reach > 0 {
                    assert!(indeterminate, "{name}: reachable error expr but tree determinate");
                }
            })
            .unwrap();
        }
    });
    for r in &rows {
        eprintln!("ZZ478 {r}");
    }
}
