//! WP-494. Additional pairs for the same migration as WP-493. Only the
//! namespace marked `@` moves. Declarations in stay.h stay put. The
//! stringized case also uses WP-493's overlay for the changed spelling.

use super::{DerivedChanged, by_outcome, evidence, migrate, refused, row};
const UNKNOWN: &str = "sema_undeclared_var_use";
const NO_VIABLE: &str = "sema_ovl_no_viable_function_in_call";

// Both specializations give Read the same array bound. Going through a
// variable template gives Kiln a complete selection place in the alias.
const PARTIAL: &str = "namespace @ { struct X {}; }
template<class T, class = void> constexpr int pick = 0;
template<class T> constexpr int pick<T, decltype(helper(T{}))> = 0;
template<class T> using Read = int[pick<T> + 1];
using R = Read<@::X>;
";

const PROBE: &str = "namespace @ { struct X {}; }
template<class T> auto probe(T x) -> decltype(helper(x));
int probe(...);
int use(@::X x) { return probe(x); }
";

// Read<X> delegates to the selected partial pre and merely attempts it post.
#[test]
fn wp494_produced_partial_becomes_attempt() {
    let v = migrate(
        "wp494_produced_partial_becomes_attempt",
        "namespace old_root { void helper(...); }",
        PARTIAL,
    );
    refused(&v);
    let partial = row(
        &v,
        DerivedChanged,
        "bindings in the match of pick<type-parameter-0-0, decltype(helper(T{}))> for <old_root::X, void>",
        "head",
    );
    assert!(
        evidence(&v)
            .iter()
            .any(|r| !r.pre && Some(r.key) == partial.key && r.kind == "PartialMatch")
    );
    row(&v, DerivedChanged, "pick<old_root::X, void>::<definition>", "resolved");
}

// Pre reaches the unsatisfied constraint. Post fails at helper first.
// This and the next pair must list both failure classes. Each failed
// partial remains an attempt and Read still produces int[1].
#[test]
fn wp494_constraint_vs_no_viable_callee() {
    let v = migrate(
        "wp494_constraint_vs_no_viable_callee",
        "namespace old_root { void helper(...); }",
        "namespace @ { struct X {}; }
template<class T, class = void> constexpr int pick = 0;
template<class T> requires false constexpr int pick<T, decltype(helper(T{}))> = 0;
template<class T> using Read = int[pick<T> + 1];
using R = Read<@::X>;
",
    );
    partial_reasons(&v, "Constraint");
}

// The return type of helper pre is int. The primary's default is void.
// Both partial matches fail and both primary specializations win.
#[test]
fn wp494_mismatch_vs_no_viable_callee() {
    let v = migrate(
        "wp494_mismatch_vs_no_viable_callee",
        "namespace old_root { int helper(...); }",
        PARTIAL,
    );
    partial_reasons(&v, "Mismatch");
}

// The same T::missing fails twice. The selected call in Read changes
// from the ADL overload to the ellipsis, both returning int.
#[test]
fn wp494_equal_failure_different_selected_overload() {
    let v = migrate(
        "wp494_equal_failure_different_selected_overload",
        "struct Base {};
namespace old_root { int choose(const Base&); }
int choose(...);
template<class T> typename T::missing choose(T);",
        "namespace @ { struct X : Base {}; }
template<class T> using Read = decltype(choose(T{}));
using R = Read<@::X>;
",
    );
    refused(&v);
    row(&v, DerivedChanged, "bindings in alias Read<old_root::X>", "slots");
    row(&v, DerivedChanged, "Read::<operands>", "written name");
}

// The written width(T{}) and the final int agree, but the produced
// alias delegated to by Read changes from Same<2UL> to Same<1UL>.
#[test]
fn wp494_equal_written_form_different_converted_argument() {
    let v = migrate(
        "wp494_equal_written_form_different_converted_argument",
        "struct Base {};
namespace old_root { constexpr int width(const Base&) { return 2; } }
constexpr int width(...) { return 1; }",
        "namespace @ { struct X : Base {}; }
template<unsigned long> struct Box { using type = int; };
template<unsigned long N> using Same = typename Box<N>::type;
template<class T> using Read = Same<width(T{})>;
using R = Read<@::X>;
",
    );
    refused(&v);
    row(&v, DerivedChanged, "bindings in alias Read<old_root::X>", "slots");
    let pre = row(&v, DerivedChanged, "bindings in alias Same<2>", "no_pair");
    let post = row(&v, DerivedChanged, "bindings in alias Same<1>", "no_pair");
    assert!(pre.pre.is_some() && post.post.is_some());
}

// Losing helper makes choose<X> fail. Read therefore selects the
// ellipsis post. A successful deduction pre leaves no deduction key.
#[test]
fn wp494_attempt_changes_enclosing_selection() {
    let v = migrate(
        "wp494_attempt_changes_enclosing_selection",
        "namespace old_root { int helper(...); }",
        "namespace @ { struct X {}; }
template<class T> auto choose(T x) -> decltype(helper(x));
int choose(...);
template<class T> using Read = decltype(choose(T{}));
using R = Read<@::X>;
",
    );
    refused(&v);
    row(&v, DerivedChanged, "bindings in alias Read<old_root::X>", "slots");
    assert!(evidence(&v).iter().any(|r| !r.pre && r.failure.as_deref() == Some("NoViableCallee")));
}

// The alias selects the ellipsis twice. Only pre attempts the template.
#[test]
fn wp494_one_sided_attempt_equal_enclosing_selection() {
    let v = migrate(
        "wp494_one_sided_attempt_equal_enclosing_selection",
        "namespace old_root { template<class T> typename T::bad choose(T); }
int choose(...);",
        "namespace @ { struct X {}; }
template<class T> using Read = decltype(choose(T{}));
using R = Read<@::X>;
",
    );
    by_outcome(&v);
    let rows = evidence(&v);
    assert!(rows.iter().any(|r| r.pre && r.kind == "Deduction"));
    assert!(rows.iter().all(|r| r.pre));
}

// The exact diagnostic changes between sema_undeclared_var_use and
// sema_ovl_no_viable_function_in_call. Both give NoViableCallee.
#[test]
fn wp494_zero_to_one_nonviable_callee() {
    let v = migrate(
        "wp494_zero_to_one_nonviable_callee",
        "namespace new_root { int helper(int); }",
        PROBE,
    );
    diagnostics(&v, UNKNOWN, NO_VIABLE);
}

#[test]
fn wp494_one_to_zero_nonviable_callee() {
    let v = migrate(
        "wp494_one_to_zero_nonviable_callee",
        "namespace old_root { int helper(int); }",
        PROBE,
    );
    diagnostics(&v, NO_VIABLE, UNKNOWN);
}

// The failed operator template deduces char[4] then char[16]. The
// selected member and the claimed function pointer stay the same.
#[test]
fn wp494_changed_attempt_argument() {
    let v = migrate(
        "wp494_changed_attempt_argument",
        "namespace old_root {
struct sink { sink &operator<<(const volatile char *); };
template<class T> typename T::bad operator<<(sink &, const T &);
extern int (*f)();
}
#define CHECK(x) do { old_root::sink s; if (x) s << #x; } while (0)",
        "namespace @ { void t() { CHECK(f()); } }",
    );
    by_outcome(&v);
    let rows = evidence(&v);
    let a = rows.iter().find(|a| a.pre && a.kind == "Deduction").unwrap();
    let b = rows.iter().find(|a| !a.pre && a.kind == "Deduction").unwrap();
    assert_ne!(a.key, b.key);
}

// Two unresolved ADL routes become one. Even the exact diagnostic is
// unchanged, so a listed difference must cover the routes themselves.
#[test]
fn wp494_unresolved_routes_only() {
    let v = migrate(
        "wp494_unresolved_routes_only",
        "namespace base { struct B {}; int helper(int); }
namespace old_root { int helper(double); }",
        "namespace @ { struct X : base::B {}; }
template<class T> auto probe(T x) -> decltype(helper(x));
int probe(...);
int use(@::X x) { return probe(x); }
",
    );
    diagnostics(&v, NO_VIABLE, NO_VIABLE);
}

fn partial_reasons(v: &super::Shard, pre: &str) {
    by_outcome(v);
    let records = evidence(v);
    let before = records.iter().find(|r| r.pre && r.kind == "PartialMatch").unwrap();
    let after = records.iter().find(|r| !r.pre && r.kind == "PartialMatch").unwrap();
    assert_eq!(before.key, after.key);
    assert_eq!(before.failure.as_deref(), Some(pre));
    assert_eq!(after.failure.as_deref(), Some("NoViableCallee"));
}

fn diagnostics(v: &super::Shard, pre: &str, post: &str) {
    by_outcome(v);
    let records = evidence(v);
    let before = records.iter().find(|r| r.pre && r.kind == "Deduction").unwrap();
    let after = records.iter().find(|r| !r.pre && r.kind == "Deduction").unwrap();
    assert_eq!(before.key, after.key);
    for (row, id) in [(before, pre), (after, post)] {
        assert_eq!(row.failure.as_deref(), Some("NoViableCallee"));
        assert_eq!(row.diagnostic.as_deref(), Some(id));
    }
}

// h<int>'s signature materializes Id<int> on the first call that needs
// it. A later use outside the failed deduction must keep the signature in
// the outcome regardless of which call saw it first. ADL finds the Base
// overload before the move and the ellipsis wins after it. Both return int.
// A separate finding on Id::<operands> cannot stand in for the actual
// Id<int> specialization used by h(2).
fn reused_signature(name: &str, calls: &str) {
    let v = migrate(
        name,
        "struct Base {};
namespace old_root { int helper(const Base &); }
int helper(...);",
        &format!(
            "{}\nnamespace @ {{ template<class> struct X : Base {{}}; }}
template<class T> using Id = decltype(helper(@::X<T>{{}}));
template<class T> Id<T> h(T);
template<bool B, class T> using enable_if_t = typename enable_if<B, T>::type;
template<class T> auto g(T t) -> decltype(h(t), enable_if_t<sizeof(T) == 1, int>());
int g(...);
{calls}
",
            super::ENABLE
        ),
    );
    refused(&v);
    row(&v, DerivedChanged, "bindings in alias Id<int>", "slots");
}

#[test]
fn wp494_reused_signature_attempt_before_use() {
    reused_signature("wp494_attempt_before_use", "int r1 = g(1); int r2 = h(2);");
}

#[test]
fn wp494_reused_signature_use_before_attempt() {
    reused_signature("wp494_use_before_attempt", "int r2 = h(2); int r1 = g(1);");
}

// Both helper overloads return int, so the base remains Tag<int>.
// Only the binding within the base-clause changes. The failed q<int>
// attempt completes D<int> before a later reader needs those bases.
fn reused_base(name: &str, reader: &str) {
    let v = migrate(
        name,
        "struct Base {};
namespace old_root { int helper(const Base &); }
int helper(...);",
        &format!(
            "{}
namespace @ {{ template<class> struct X : Base {{}}; }}
template<class> struct Tag {{}};
template<class T> struct D : Tag<decltype(helper(@::X<T>{{}}))> {{}};
template<bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template<class T, class = enable_if_t<sizeof(D<T>) == 0>> int q(T);
int q(...);
int attempt = q(1);
D<int>* p = nullptr;
{reader}
",
            super::ENABLE
        ),
    );
    if reader.is_empty() {
        // Only the failed substitution used D. The independent operand
        // comparison may still refuse, so check the base rows themselves.
        let records = evidence(&v);
        for pre in [false, true] {
            assert!(records.iter().any(|r| r.pre == pre && r.kind == "BaseClause"));
        }
        // The base contributes a strict difference, waived by R4.
        // Only the independent differences can count against R1.
        refused(&v);
        let base = row(&v, DerivedChanged, "bindings in the base-clause of D<int>", "slots");
        assert!(records.iter().all(|r| Some(r.key) == base.key));
        let blocked: u64 = v.causes.as_ref().unwrap().not_waived.iter().map(|n| n.keys).sum();
        assert_eq!(blocked, 1);
        assert!(
            v.verdict.as_ref().unwrap().findings.iter().any(|f| {
                f.kind == DerivedChanged && f.name == "D<int>::<definition>::<operands>"
            })
        );
        return;
    }
    refused(&v);
    let base = row(&v, DerivedChanged, "bindings in the base-clause of D<int>", "slots");
    assert!(
        !v.blame
            .as_ref()
            .unwrap()
            .attempts
            .iter()
            .any(|r| Some(r.key) == base.key && r.unplaced.is_none())
    );
}

#[test]
fn wp494_reused_base_conversion() {
    reused_base("wp494_conversion", "Tag<int>* converted = p;");
}

#[test]
fn wp494_reused_base_deduction() {
    // Qualify the call so ADL cannot be a second reader of the bases.
    reused_base("wp494_deduction", "template<class T> int read(Tag<T>*); int use = ::read(p);");
}

#[test]
fn wp494_reused_base_completion() {
    reused_base("wp494_completion", "D<int> complete;");
}

#[test]
fn wp494_reused_base_attempt_only() {
    reused_base("wp494_attempt_only", "");
}

#[test]
fn wp494_unplaced_partial_requires_the_exact_failure_diagnostic() {
    let v = migrate(
        "wp494_unplaced_diagnostic",
        "namespace old_root { int helper(int); }",
        "namespace @ { struct X {}; }
template<class T, class = void> struct Switch { static constexpr int n = 0; };
template<class T> struct Switch<T, decltype(helper(T{}))> { static constexpr int n = 1; };
int f() { return Switch<@::X>::n; }
",
    );
    refused(&v);
    let [finding] = v.verdict.as_ref().unwrap().findings.as_slice() else {
        panic!("one strict delta")
    };
    assert_eq!(finding.kind, DerivedChanged);
    assert_ne!(finding.pre, finding.post);
    let blame = v.blame.as_ref().unwrap();
    let [field] = blame.fields.as_slice() else { panic!("one field") };
    assert_eq!(blame.names[usize::try_from(field.name).unwrap()], "attempt");
    let [reason] = blame.reasons.as_slice() else { panic!("one place refusal") };
    assert_eq!(
        blame.names[usize::try_from(reason.name).unwrap()],
        "place/incomplete UnrecordedSelection"
    );
    let rows = &blame.attempts;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| Some(r.key) == finding.key));
    for (pre, id) in [(true, NO_VIABLE), (false, UNKNOWN)] {
        assert!(rows.iter().any(|r| r.pre == pre
            && r.kind == "PartialMatch"
            && r.place_refused
            && r.unplaced.as_deref() == Some("UnrecordedSelection")
            && r.failure.as_deref() == Some("NoViableCallee")
            && r.diagnostic.as_deref() == Some(id)));
    }
}

#[test]
fn wp494_bare_variable_use_is_compared() {
    let v = migrate(
        "wp494_bare",
        "",
        "namespace @ { struct B {}; }
struct A {};
template<class U, class V> struct is_base { static constexpr bool value = __is_base_of(U,V); };
static_assert(!is_base<A, @::B>::value);
",
    );
    assert_eq!(super::kind(&v), super::VerdictKind::Verified);
    let rows = &v.blame.as_ref().unwrap().attempts;
    for pre in [false, true] {
        assert!(rows.iter().any(|r| r.pre == pre
            && r.kind == "VarInit"
            && r.unplaced.as_deref() == Some("UnsweptHook")
            && !r.place_refused));
    }
}

#[test]
fn wp494_reused_base_return() {
    reused_base("wp494_return", "Tag<int>* convert(D<int>* x) { return x; }");
}

#[test]
fn wp494_reused_base_reference() {
    reused_base("wp494_reference", "void bind(D<int>& x) { Tag<int>& ref = x; }");
}

#[test]
fn wp494_reused_base_static_cast() {
    reused_base("wp494_cast", "Tag<int>* converted = static_cast<Tag<int>*>(p);");
}

// The selection still produces Tag<int>. Changing only the lookup of
// helper inside D's base isolates whether the base reader was recorded.
fn selective_base(name: &str, user: &str) -> super::Shard {
    migrate(
        name,
        "struct Base {};
namespace old_root { int helper(const Base &); }
int helper(...);",
        &format!(
            "{}
template<bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
namespace @ {{ template<class> struct X : Base {{}}; }}
struct A {{}};
template<class T> struct Tag {{ int x = 0; }};
template<class T, bool> struct SelTag {{ using type = Tag<T>; }};
template<class T> struct D : SelTag<T, __is_base_of(A, decltype(helper(@::X<T>{{}})))>::type {{}};
template<class T, class = enable_if_t<sizeof(D<T>) == 0>> int q(T);
int q(...);
{user}
",
            super::ENABLE
        ),
    )
}

#[test]
fn wp494_member_pointer_cast_reads_the_base_in_either_order() {
    for (spelling, ty) in [("direct", "int Tag<int>::*"), ("alias", "BaseMP")] {
        let cast =
            format!("int D<int>::* pm = nullptr; int Tag<int>::* bm = static_cast<{ty}>(pm);");
        for (order, body) in
            [("cold", format!("{cast} int r = q(1);")), ("warm", format!("int r = q(1); {cast}"))]
        {
            let v = selective_base(
                &format!("wp494_mp_{spelling}_{order}"),
                &format!("using BaseMP = int Tag<int>::*; void f() {{ {body} }}"),
            );
            refused(&v);
            let base = row(&v, DerivedChanged, "bindings in the base-clause of D<int>", "slots");
            let records = &v.blame.as_ref().unwrap().attempts;
            assert!(!records.iter().any(|r| Some(r.key) == base.key && r.unplaced.is_none()));
        }
    }
}

#[test]
fn wp494_failed_base_deduction_agrees_in_both_orders() {
    let check = |name, body| {
        let v = selective_base(
            name,
            &format!(
                "namespace ns {{ template<class U> int tb(int, Tag<U>*); }}
template<class T> concept CanTb = requires (T* dp) {{ ns::tb(\"bad\", dp); }};
{body}"
            ),
        );
        refused(&v);
        let mut rows: Vec<_> =
            v.verdict.as_ref().unwrap().findings.iter().map(|f| (f.name.clone(), f.kind)).collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        assert!(
            rows.iter().any(|(name, kind)| name == "D<int>::<definition>::<operands>"
                && *kind == DerivedChanged)
        );
        let records = evidence(&v);
        for pre in [false, true] {
            assert!(records.iter().any(|r| r.pre == pre && r.kind == "BaseClause"));
        }
        rows
    };
    let warm = check("wp494_tb_warm", "int r = q(1); static_assert(!CanTb<D<int>>);");
    let cold = check("wp494_tb_cold", "static_assert(!CanTb<D<int>>); int r = q(1);");
    assert_eq!(warm, cold);
}
