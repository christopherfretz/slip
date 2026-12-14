//! WP-356: the bringers of a non-member function's `h_op` row (`spec/migrate.md`
//! §2.2, kind 7) come from Kiln's associated entities of each parameter type
//! (`kiln_ast::assoc::associated_entities_with_bringers`, `spec/ast.md` §29.2, Kiln
//! WP-4808), dependent template-ids included, and only from the parameters every
//! call passes ([dcl.fct.default]: a parameter with a default argument, and a
//! parameter pack, can be left out). The engine's image of each converged plan is
//! checked as well. Since WP-407 the row (class `h_reach`) is forward-only: a
//! function kept by the policy holds none of its bringers, so the tests read a
//! staying function's bringers from the reaches the plan reports lost.

use super::{Done, Fixture, converge, engine};

/// Whatever the engine planned, it must not be a wrong image: no `pin_none`, and an
/// edited image compiles and (on the verify target) verifies.
fn assert_sound(done: &Done) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "pin_none\n{}", done.summary());
    if e.edited {
        assert!(e.clang_ok, "edited image does not compile\n{}", done.summary());
        assert_ne!(e.verified, Some(false), "verify rejects the edited image\n{}", done.summary());
    }
}

/// The types whose reach of a staying function the plan let go, sorted (WP-407): with
/// the function staying and its bringers moving, those bringers.
fn lost_from(got: &Done) -> Vec<String> {
    let mut v: Vec<String> = got.out.adl_reach_lost.iter().map(|r| r.from_name.clone()).collect();
    v.sort();
    v.dedup();
    v
}

fn plan(tag: &str, src: &str, policy: &str) -> Done {
    let got = converge(tag, &[("t.cpp", src)], &[("t.cpp", &[])], policy);
    assert_sound(&got);
    got
}

/// Review 84r2 F6 ([dcl.fct.default], [basic.lookup.argdep]/2): client
/// `fromJSON(v, out)` omits the defaulted `Path` and associates only `Value`'s
/// namespace, so `Path` does not bring `fromJSON`. With the function and `Path`
/// staying, the reach from `Value` alone is lost.
#[test]
fn wp356_defaulted_parameter_is_not_a_bringer() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
struct Path { int p = 0; };
inline bool fromJSON(const Value &e, int &out, Path p = Path{}) { out = e.v + p.p; return true; }
int unrelated() { return 42; }
} }
";
    let got =
        plan("wp356_default_arg", src, "stay legacy::json::Path\nstay legacy::json::fromJSON");
    assert_eq!(lost_from(&got), ["legacy::json::Value"], "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
    // `Value` brings it: the two stay together.
    let got = plan("wp356_default_arg_value", src, "stay legacy::json::Value");
    assert!(got.stays("legacy::json::fromJSON"), "{}", got.summary());
    // `Path` alone does not hold it.
    let got = plan("wp356_default_arg_path", src, "stay legacy::json::Path");
    assert!(!got.stays("legacy::json::fromJSON"), "{}", got.summary());
}

/// A default argument added by a later declaration ([dcl.fct.default]/4) leaves
/// the parameter out of every call that omits it as well: Kiln's minimum argument
/// count is read across the declarations.
#[test]
fn wp356_default_added_by_a_redeclaration_is_not_a_bringer() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
struct Path { int p = 0; };
bool fromJSON(const Value &e, int &out, Path p);
inline bool fromJSON(const Value &e, int &out, Path p = Path{}) { out = e.v + p.p; return true; }
int unrelated() { return 42; }
} }
";
    let got =
        plan("wp356_redecl_default", src, "stay legacy::json::Path\nstay legacy::json::fromJSON");
    assert_eq!(lost_from(&got), ["legacy::json::Value"], "{}", got.summary());
}

/// Every parameter without a default brings the function: a call passes all of
/// them. With `B` and the function staying, `A` is free.
#[test]
fn wp356_every_required_parameter_brings() {
    let src = "namespace legacy { namespace json {
struct A { int v; };
struct B { int v; };
struct C { int v; };
inline int pair(const A &a, const B &b, C c = C{}) { return a.v + b.v + c.v; }
int unrelated() { return 42; }
} }
";
    let got = plan("wp356_required", src, "stay legacy::json::B\nstay legacy::json::pair");
    assert!(!got.stays("legacy::json::A"), "{}", got.summary());
    assert!(!got.stays("legacy::json::C"), "{}", got.summary());
    let got = plan("wp356_required_c", src, "stay legacy::json::C\nstay legacy::json::pair");
    assert_eq!(lost_from(&got), ["legacy::json::A", "legacy::json::B"], "{}", got.summary());
}

/// A parameter pack before a required parameter is left out of the count: `B`,
/// after the pack, is passed by every call and brings `mid` as `A` does. With `B`
/// and the function staying, `A` is free (the function stays with one bringer).
#[test]
fn wp356_pack_before_a_required_parameter() {
    let src = "namespace legacy { namespace json {
struct A { int v; };
struct B { int v; };
template<class T> struct Box { T v; };
template<class... Ts> int mid(const A &a, const Box<Ts> &...bs, const B &b) {
    return a.v + b.v + int(sizeof...(bs));
}
int unrelated() { return 42; }
} }
";
    let got = plan("wp356_pack_mid", src, "stay legacy::json::B\nstay legacy::json::mid");
    assert!(!got.stays("legacy::json::A"), "{}", got.summary());
}

/// Kiln records no minimum argument count for a function of more than 254
/// parameters (`DeclArena::min_args`). Which parameters every call passes is then
/// unknown, and the extract refuses rather than guess its bringers.
#[test]
fn wp356_no_minimum_argument_count_refuses() {
    let params: Vec<String> = (0..255).map(|i| format!("int p{i}")).collect();
    let src = format!(
        "namespace legacy {{\nstruct Value {{ int v; }};\n\
         inline int wide(const Value &v, {}) {{ return v.v; }}\n\
         int unrelated() {{ return 42; }}\n}}\n",
        params.join(", ")
    );
    let (_tree, _scratch, err) =
        Fixture::try_build("wp356_wide", &[("t.cpp", &src)], &[("t.cpp", &[])])
            .err()
            .expect("a function with no recorded minimum argument count must refuse");
    assert!(
        err.starts_with("lookup_unknown:") && err.contains("minimum argument count"),
        "expected lookup_unknown, got: {err}"
    );
}

/// A call prefix that omits several defaults: only calls that pass `a` find
/// `combine` in `legacy::json` (`combine(1)` and `combine(1, x)` associate no class
/// of it, and a default cannot be skipped to pass a later one), so `A`, the first
/// defaulted parameter of the namespace, is the bringer, and `B` and `C`, passed
/// only after `a`, are not.
#[test]
fn wp356_call_prefix_omitting_several_defaults() {
    let src = "namespace other { struct X { int v; }; }
namespace legacy { namespace json {
struct A { int v; };
struct B { int v; };
struct C { int v; };
inline int combine(int n, other::X x = other::X{}, A a = A{}, B b = B{}, C c = C{}) {
    return n + x.v + a.v + b.v + c.v;
}
int unrelated() { return 42; }
} }
";
    let got = plan(
        "wp356_prefix",
        src,
        "stay legacy::json::B\nstay legacy::json::C\nstay legacy::json::combine",
    );
    assert_eq!(lost_from(&got), ["legacy::json::A"], "{}", got.summary());
    let got = plan("wp356_prefix_a", src, "stay legacy::json::A");
    assert!(got.stays("legacy::json::combine"), "{}", got.summary());
    let got = plan("wp356_prefix_c", src, "stay legacy::json::C");
    assert!(!got.stays("legacy::json::combine"), "{}", got.summary());
}

/// A function parameter pack can be empty, so it brings nothing: `Value` holds
/// `count`, and `Box`, the pack's class template, does not.
#[test]
fn wp356_parameter_pack_is_not_a_bringer() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
template<class T> struct Box { T v; };
template<class... Ts> int count(const Value &v, const Box<Ts> &...bs) { return v.v + int(sizeof...(bs)); }
int unrelated() { return 42; }
} }
";
    let got = plan("wp356_pack", src, "stay legacy::json::Box\nstay legacy::json::count");
    assert_eq!(lost_from(&got), ["legacy::json::Value"], "{}", got.summary());
    let got = plan("wp356_pack_box", src, "stay legacy::json::Box");
    assert!(!got.stays("legacy::json::count"), "{}", got.summary());
}

/// A pack after defaults: its elements follow every defaulted parameter, so a call
/// that passes one passes `p`. `Path`, the first defaulted parameter of the
/// namespace, brings `tail`; the pack's `Box` does not. With a required `Value`,
/// `Value` alone brings `tail2`.
#[test]
fn wp356_pack_with_defaults() {
    let src = "namespace legacy { namespace json {
struct Value { int v; };
struct Path { int p = 0; };
template<class T> struct Box { T v; };
template<class... Ts> int tail(int n, Path p = Path{}, const Box<Ts> &...bs) {
    return n + p.p + int(sizeof...(bs));
}
template<class... Ts> int tail2(const Value &v, Path p = Path{}, const Box<Ts> &...bs) {
    return v.v + p.p + int(sizeof...(bs));
}
int unrelated() { return 42; }
} }
";
    let got = plan("wp356_pack_default", src, "stay legacy::json::Box\nstay legacy::json::tail");
    assert_eq!(lost_from(&got), ["legacy::json::Path"], "{}", got.summary());
    let got = plan(
        "wp356_pack_default2",
        src,
        "stay legacy::json::Box\nstay legacy::json::Path\nstay legacy::json::tail2",
    );
    assert_eq!(lost_from(&got), ["legacy::json::Value"], "{}", got.summary());
}

/// A pack is the only tie. A call finds `only` in `legacy::json` by
/// argument-dependent lookup only when it passes at least one pack element, and
/// every element is a `Box` specialization: Kiln gives the pack's associated
/// entities per element (`spec/ast.md` §29.2, Kiln WP-4926), so `Box` brings
/// every such call, and `only` stays with it. Before Kiln WP-4926 the pack's set
/// was empty, and `only` moved away from its staying class template, which breaks
/// a client's `only(b)` (WP-363).
#[test]
fn wp363_a_pack_alone_brings_its_class_template() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class... Ts> int only(const Box<Ts> &...bs) { return int(sizeof...(bs)); }
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_pack_only", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::only"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
    let got = plan("wp363_pack_only_fn", src, "stay legacy::json::only");
    assert_eq!(lost_from(&got), ["legacy::json::Box"], "{}", got.summary());
}

/// A pack after a parameter of no class: `int n` associates nothing, so every
/// call that finds `mix` in `legacy::json` passes a pack element, and `Box`
/// brings it.
#[test]
fn wp363_a_pack_after_a_parameter_of_no_class() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class... Ts> int mix(int n, const Box<Ts> &...bs) { return n + int(sizeof...(bs)); }
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_pack_mix", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::mix"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
}

/// A nested pattern: each element of `const Box<Box<Ts>> &...` is a `Box`
/// specialization, so `Box` brings `nested` as it brings `only`.
#[test]
fn wp363_a_nested_pack_pattern() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class... Ts> int nested(const Box<Box<Ts>> &...bs) { return int(sizeof...(bs)); }
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_pack_nested", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::nested"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
}

/// A pack of a member class template: each element of `const Outer::Box<Ts> &...`
/// associates `Outer` and its namespace ([basic.lookup.argdep]/3.2), so `Outer`
/// brings `member`.
#[test]
fn wp363_a_pack_of_a_member_class_template() {
    let src = "namespace legacy { namespace json {
struct Outer { template<class T> struct Box { T v; }; };
template<class... Ts> int member(const Outer::Box<Ts> &...bs) { return int(sizeof...(bs)); }
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_pack_member", src, "stay legacy::json::Outer");
    assert!(got.stays("legacy::json::member"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
}

/// A pack in a member function template: `s.only(b)` names a member of `S`, and
/// argument-dependent lookup is not done when lookup finds a class member
/// ([basic.lookup.argdep]/3.1), so the pack ties `only` to nothing and it gets no
/// `h_op` row. `only` is `S`'s text and moves with `S` away from the staying `Box`
/// in a sound image, at this pin and before Kiln WP-4926 alike.
#[test]
fn wp363_a_pack_in_a_member_function_template() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
struct S {
    template<class... Ts> int only(const Box<Ts> &...bs) const;
    template<class... Ts> int inline_only(const Box<Ts> &...bs) const { return int(sizeof...(bs)); }
};
template<class... Ts> int S::only(const Box<Ts> &...bs) const { return int(sizeof...(bs)); }
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_pack_member_fn", src, "stay legacy::json::Box");
    assert!(!got.stays("legacy::json::S"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
    let got = plan("wp363_pack_member_fn_s", src, "stay legacy::json::S");
    assert!(!got.stays("legacy::json::Box"), "{}", got.summary());
}

/// Two packs whose bringers are disjoint. A pack that is not last is deduced
/// from nothing, so a call names it: `two<int>(b)` passes one `Box` element and
/// no `Wrap` one, and `two<>(w)` one `Wrap` element and no `Box` one (clang 19
/// accepts both). Each call finds `two` in `legacy::json` only through the
/// element it passes, so each pack makes a row of its own, and `two` stays with
/// whichever of `Box` and `Wrap` stays. The packs' common bringers are none: a
/// row of those holds nothing, `two` moves alone, and both calls break (WP-363
/// review).
#[test]
fn wp363_two_packs_with_disjoint_bringers_each_hold() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class T> struct Wrap { T v; };
template<class... Ts, class... Us> int two(const Box<Ts> &...bs, const Wrap<Us> &...ws) {
    return int(sizeof...(bs) + sizeof...(ws));
}
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_two_disjoint_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
    let got = plan("wp363_two_disjoint_wrap", src, "stay legacy::json::Wrap");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
    // Controls: with both staying `two` stays, and with neither it is free.
    let got =
        plan("wp363_two_disjoint_both", src, "stay legacy::json::Box\nstay legacy::json::Wrap");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
    let got = plan("wp363_two_disjoint_neither", src, "stay legacy::json::unrelated");
    assert!(!got.stays("legacy::json::two"), "{}", got.summary());
    assert!(!got.stays("legacy::json::Box"), "{}", got.summary());
    assert!(!got.stays("legacy::json::Wrap"), "{}", got.summary());
}

/// Two packs whose bringers overlap in `Box`: every element of the second pack is
/// a `Wrap<Box<U>>`, which brings `Wrap` and `Box`. A call that passes only `Box`
/// elements does not associate `Wrap`, so `Wrap` alone does not hold `two`, and
/// `Box`, which every element of either pack brings, does. The second pack's row
/// holds whenever the first one's does and is left out. A row of the union of
/// the packs' bringers would keep `two` with `Wrap`.
#[test]
fn wp363_two_packs_with_overlapping_bringers() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
template<class T> struct Wrap { T v; };
template<class... Ts, class... Us> int two(const Box<Ts> &...bs, const Wrap<Box<Us>> &...ws) {
    return int(sizeof...(bs) + sizeof...(ws));
}
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_two_overlap_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::two"), "{}", got.summary());
    let got = plan("wp363_two_overlap_wrap", src, "stay legacy::json::Wrap");
    assert!(!got.stays("legacy::json::two"), "{}", got.summary());
}

/// A pack before a defaulted parameter. The pack is not last, so a call names it:
/// `pd<int>(b)` passes one `Box` element and omits `p`, and `pd<>(Path{})` passes
/// `p` alone (clang 19 accepts both). Each call finds `pd` in `legacy::json` only
/// through what it passes, so `pd` stays with whichever of `Box` and `Path`
/// stays. Before WP-363's review the first defaulted parameter made the row
/// whatever came before it, and `pd` moved away from a staying `Box`.
#[test]
fn wp363_a_pack_before_a_defaulted_parameter() {
    let src = "namespace legacy { namespace json {
template<class T> struct Box { T v; };
struct Path { int p = 0; };
template<class... Ts> int pd(const Box<Ts> &...bs, Path p = Path{}) {
    return p.p + int(sizeof...(bs));
}
int unrelated() { return 42; }
} }
";
    let got = plan("wp363_pack_default_box", src, "stay legacy::json::Box");
    assert!(got.stays("legacy::json::pd"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
    let got = plan("wp363_pack_default_path", src, "stay legacy::json::Path");
    assert!(got.stays("legacy::json::pd"), "{}", got.summary());
    // Controls: with both staying `pd` stays, and with neither it is free.
    let got =
        plan("wp363_pack_default_both", src, "stay legacy::json::Box\nstay legacy::json::Path");
    assert!(got.stays("legacy::json::pd"), "{}", got.summary());
    let got = plan("wp363_pack_default_neither", src, "stay legacy::json::unrelated");
    assert!(!got.stays("legacy::json::pd"), "{}", got.summary());
    assert!(!got.stays("legacy::json::Box"), "{}", got.summary());
    assert!(!got.stays("legacy::json::Path"), "{}", got.summary());
}

/// The shapes the retired written-name read covered, now from Kiln's record: a
/// dependent template-id of a class template of the function's namespace through
/// pointers, references, arrays and an alias template ([basic.lookup.argdep]/3.2).
/// Each function stays with the staying class template.
#[test]
fn wp356_class_template_bringer_through_compound_types() {
    let src = "namespace legacy {
template<class T> struct Box { T v; };
template<class T> using BoxRef = Box<T>;
template<class T> int by_ptr(const Box<T> *b) { return b->v; }
template<class T> int by_ptr_ptr(Box<T> *const *b) { return (*b)->v; }
template<class T> int by_rref(Box<T> &&b) { return b.v; }
template<class T> int by_array(const Box<T> a[2]) { return a[0].v; }
template<class T> int by_array_ref(const Box<T> (&a)[2]) { return a[0].v; }
template<class T, int N> int by_dep_array_ref(const Box<T> (&a)[N]) { return a[0].v; }
template<class T> int by_unbounded_ptr(const Box<T> (*a)[]) { return a ? 1 : 0; }
template<class T> int by_alias(const BoxRef<T> &b) { return b.v; }
template<class T> int by_member_ptr(int Box<T>::*m) { return m ? 1 : 0; }
int unrelated() { return 42; }
}
";
    let got = plan("wp356_shapes", src, "stay legacy::Box");
    for f in [
        "by_ptr",
        "by_ptr_ptr",
        "by_rref",
        "by_array",
        "by_array_ref",
        "by_dep_array_ref",
        "by_unbounded_ptr",
        "by_alias",
        "by_member_ptr",
    ] {
        assert!(got.stays(&format!("legacy::{f}")), "{f}: {}", got.summary());
    }
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
}

/// Review 84r2 F5, first part ([basic.lookup.argdep]/3: an inline namespace adds
/// its enclosing namespace): the class template is in `legacy::v1` (inline), the
/// operator in `legacy`, and `Box<T>` brings it.
#[test]
fn wp356_operator_template_of_inline_namespace_class_template_stays() {
    let src = "namespace legacy {
inline namespace v1 { template<class T> struct Box { T v; }; }
template<class T> bool operator==(const Box<T> &l, int r) { return l.v == r; }
int unrelated() { return 42; }
}
";
    let got = plan("wp356_inline_tmpl", src, "stay legacy::v1::Box");
    assert!(got.stays("legacy::operator=="), "{}", got.summary());
}

/// A member type of the current instantiation (`Inner` in `Outer<T>`): before
/// Kiln WP-4862 its guaranteed associated classes wrongly held `Inner` and
/// `Outer`; since WP-4862 they hold none, as each specialisation has its own
/// classes (`spec/ast.md` §29.2). Its associated namespaces are the same either
/// way. The extract reads only the namespaces and the bringers of the
/// function's own namespace, never the classes. Such a parameter type is written only inside `Outer`, by a member
/// or a friend: a member is not a non-member function, and a friend defined in
/// the class is its class's text, so neither makes a row. A non-member function
/// that names the member as `typename Outer<T>::Inner` stays with `Outer`.
#[test]
fn wp356_member_type_of_a_class_template_reads_only_namespaces() {
    let src = "namespace legacy {
template<class T> struct Outer {
    struct Inner { T v; };
    friend bool operator==(const Inner &l, const Inner &r) { return l.v == r.v; }
    static bool same(const Inner &l, const Outer &r) { return true; }
};
template<class T> bool probe(const typename Outer<T>::Inner &i, int r) { return i.v == r; }
int unrelated() { return 42; }
}
";
    let got = plan("wp356_cur_inst", src, "stay legacy::Outer");
    assert!(got.stays("legacy::probe"), "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    let got = plan("wp356_cur_inst_probe", src, "stay legacy::probe");
    assert_eq!(lost_from(&got), ["legacy::Outer"], "{}", got.summary());
    let got = plan("wp356_cur_inst_movers", src, "");
    for name in ["legacy::Outer", "legacy::probe"] {
        assert!(!got.stays(name), "{name}: {}", got.summary());
    }
}

/// Kiln WP-4862 (WP-362) changes only the associated classes of a member type of
/// the current instantiation, which the extract does not read, so the rows are
/// as before. `Outer<T>::Iter`'s `operator==` is a hidden friend of a member
/// class of a class template (LLVM's `DenseSetImpl<...>::Iterator`): its
/// parameter is such a type, and the friend is its class's text, so it makes no
/// row and holds nothing. The free `operator<` names the member as
/// `typename Outer<T>::Inner`: Kiln associates `legacy`, brought by `Outer`
/// (WP-4808), so the operator and `Outer` stay together, and with no policy
/// both move.
#[test]
fn wp362_current_instantiation_member_bringers_unchanged() {
    let src = "namespace legacy {
template<class T> struct Outer {
    struct Inner { T v; };
    class Iter {
        T v;
        friend bool operator==(const Iter &l, const Iter &r) { return l.v == r.v; }
    };
};
template<class T> bool operator<(const typename Outer<T>::Inner &l, int r) { return l.v < r; }
struct Other { int v; };
int unrelated() { return 42; }
}
";
    let got = plan("wp362_cur_inst_op", src, "stay legacy::Outer");
    assert!(got.stays("legacy::operator<"), "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    assert!(!got.stays("legacy::Other"), "{}", got.summary());
    let got = plan("wp362_cur_inst_op_free", src, "stay legacy::operator<");
    assert_eq!(lost_from(&got), ["legacy::Outer"], "{}", got.summary());
    let got = plan("wp362_cur_inst_op_other", src, "stay legacy::Other");
    for name in ["legacy::Outer", "legacy::operator<"] {
        assert!(!got.stays(name), "{name}: {}", got.summary());
    }
    let got = plan("wp362_cur_inst_op_movers", src, "");
    for name in ["legacy::Outer", "legacy::operator<"] {
        assert!(!got.stays(name), "{name}: {}", got.summary());
    }
}
