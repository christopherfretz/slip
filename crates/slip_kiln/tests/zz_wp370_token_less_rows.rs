//! Review probe (WP-370, Kiln WP-4790): Slip parses with
//! `-fkiln-written-ref-keys` on (`parse.rs`), so the token-less rows Kiln
//! WP-4790 adds (`DeclInit`, `LambdaCapture`, `DecltypeScope`, `ReturnInit`,
//! `TypeQuery`, `ThrowInit`, `NewInit`, `ConditionalArm`) reach every reader of
//! `token_less_selections()`: the kind-7 holds extraction
//! (`slip_refactor::relocate::holds`, step 4, which exempts token-less rows
//! from its non-member-function filter) and the `m4.rq.token_less` counter.
//! This prints each row (role, how, route state, route count) and checks that
//! none would make the holds extraction refuse (`lookup_unknown`): no
//! `Incomplete` route set, and no ADL/Both row without one.
//! Run: `cargo test -p slip_kiln --test zz_wp370_token_less_rows -- --nocapture`.

use slip_kiln::kiln::ast::written_refs::{RefLookup, RouteState};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

const SRC: &str = "namespace legacy {\n\
  struct C { template <class T> C(T) {} C(const C&) = default; };\n\
  struct D { template <class T> operator T() const { return T(); } };\n\
  template <class T> struct Box { T t; };\n\
  template <class T> Box(T) -> Box<T>;\n\
  template <class T> T id(T t) { return t; }\n\
  struct P { int a; int b; };\n\
}\n\
legacy::C r1() { return 1; }\n\
legacy::C r2() { return {2}; }\n\
void t1() { throw legacy::C(1); }\n\
int c1(bool b) { legacy::D d; int x = b ? d : 1; return x; }\n\
void n1() { auto* p = new auto(legacy::C(2)); delete p; }\n\
void d1() { legacy::D d; int x = d; (void)x; auto y = legacy::Box{1}; (void)y; auto z = legacy::id(3); (void)z; }\n\
void l1() { auto l = [c = legacy::C(3)] { (void)c; }; l(); }\n\
unsigned long q1() { return sizeof(legacy::id(1)) + alignof(decltype(legacy::id(2))); }\n\
int s1() { legacy::P p{1, 2}; auto [a, b] = p; return a + b; }\n\
template <class T> T g1(T t) { auto u = legacy::id(t); return u; }\n\
int g2() { return g1(4); }\n";

#[test]
fn zz_wp370_token_less_rows() {
    let files = [("main.cpp", SRC)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let (errors, rows) = parse_with_tables(&snippet, &Extra::default(), |p| {
        let refs = &p.ast.written_refs;
        let rows: Vec<(String, RefLookup, RouteState, usize, bool)> = refs
            .token_less_selections()
            .map(|r| {
                (
                    format!("{:?}", r.role),
                    r.how,
                    refs.token_less_route_state(r),
                    refs.token_less_routes(r).len(),
                    r.entity.is_some(),
                )
            })
            .collect();
        (p.errors, rows)
    })
    .expect("snippet parses");
    assert_eq!(errors, 0);
    let mut by_role = std::collections::BTreeMap::<String, usize>::new();
    for (role, how, state, n, ent) in &rows {
        println!("row {role} how={how:?} state={state:?} routes={n} entity={ent}");
        *by_role.entry(role.clone()).or_default() += 1;
    }
    println!("token_less rows: {} {by_role:?}", rows.len());
    for (role, how, state, n, _) in &rows {
        assert!(*state != RouteState::Incomplete, "{role}: incomplete route set");
        if *state == RouteState::NotInScope || *n == 0 {
            assert!(
                !matches!(how, RefLookup::Adl | RefLookup::Both) || *state == RouteState::Complete,
                "{role}: {how:?} with no route set"
            );
        }
    }
}
