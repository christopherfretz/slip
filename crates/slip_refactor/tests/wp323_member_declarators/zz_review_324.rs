//! Review of WP-324 (PR #145): end-to-end WA hunt over certified in-place
//! member declarators. Each case reports engine outcome, image, Clang exits
//! and verify; the safety assertion is "no accepted image whose program
//! behaviour differs from the pre image" (a WA).
use super::{
    case_exits, converge, engine, engine_text, link_pair_policy, one, pair_verify, verify_cli,
    verify_target,
};

const HEAD: &str = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
";

/// Runs one case, prints everything, and fails on a WA (verify/engine
/// accepted an image whose exit differs from the pre image, or that Clang
/// rejects while verify accepts).
fn probe(tag: &str, body: &str, policy: &str, forms: &[&str]) -> (bool, String) {
    let source = format!("{HEAD}#include \"lookup.h\"\n{body}");
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge(tag, &files, &one("m.cpp"), policy);
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let exits = case_exits(&done, &["m.cpp"]);
    eprintln!(
        "zz324 {tag}: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={:?}\n--- image ---\n{image}\n---",
        e.accepted, e.edited, e.clang_ok, e.verified, e.refusals
    );
    if e.verified == Some(false) {
        eprintln!(
            "zz324 {tag}: verify outcome {:?}",
            e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|o| &o.0)
        );
    }
    if e.accepted && e.edited {
        if verify_target() && e.verified == Some(true) {
            assert!(e.clang_ok, "{tag}: WA verify accepted an image clang rejects");
            assert_eq!(exits.0, exits.1, "{tag}: WA verify accepted a behaviour change");
        }
        for f in forms {
            assert!(image.contains(f), "{tag}: missing {f}:\n{image}");
        }
    }
    (e.accepted && e.edited && e.clang_ok, image)
}

/// A wrong twin of an admitted image: Clang compiles it; verify must reject.
fn wrong_twin(tag: &str, body: &str, policy: &str, image: &str, from: &str, to: &str) {
    let source = format!("{HEAD}#include \"lookup.h\"\n{body}");
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    assert!(image.contains(from), "{tag}: {from} not in image:\n{image}");
    let wrong = image.replace(from, to);
    let root = std::path::PathBuf::from(std::env::var("SLIP_TEST_ROOT").unwrap())
        .join("zz324_twins")
        .join(tag);
    std::fs::create_dir_all(&root).unwrap();
    let post = [("m.cpp", wrong.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let (link, pre, post_exit) = link_pair_policy(&root, &(tag, &files, &post, &["m.cpp"]), policy);
    eprintln!("zz324 twin {tag}: link={link:?} exits pre={pre:?} post={post_exit:?}");
    if let Some(outcome) = pair_verify(&root, tag, &["m.cpp"], policy) {
        eprintln!("zz324 twin {tag}: verify {outcome:?}");
        assert!(
            matches!(outcome, verify_cli::Outcome::Rejected(_)),
            "{tag}: WA verify did not reject the wrong twin: {outcome:?}"
        );
    }
}

const P: &str = "stay legacy::stays";

#[test]
fn zz324_a_named_class_return() {
    let body = "struct R { int v; };
namespace legacy { struct X { R get(); }; }
R X::get() { return {7}; }
int main() { return X{}.get().v - 7 + stays(); }
";
    let (ok, image) = probe("zz324_a", body, P, &["R acme::X::get()"]);
    if ok {
        wrong_twin("zz324_a_body", body, P, &image, "return {7};", "return {8};");
    }
}

#[test]
fn zz324_b_moving_class_return() {
    let body = "namespace legacy { struct Y { int v = 7; }; struct X { Y get(); }; }
Y X::get() { return {}; }
int main() { return X{}.get().v - 7 + stays(); }
";
    probe("zz324_b", body, P, &["acme::X::get()"]);
}

#[test]
fn zz324_c_template_id_return() {
    let body = "template <class T> struct Box { T v; };
namespace legacy { struct X { Box<int> get(); }; }
Box<int> X::get() { return {7}; }
int main() { return X{}.get().v - 7 + stays(); }
";
    let (ok, image) = probe("zz324_c", body, P, &["Box<int> acme::X::get()"]);
    if ok {
        // Return type changed in both declaration and definition.
        let changed = image
            .replace("struct X { Box<int> get(); }", "struct X { Box<long> get(); }")
            .replace("Box<int> acme::X::get()", "Box<long> acme::X::get()");
        wrong_twin("zz324_c_ret", body, P, &changed, "Box<long>", "Box<long>");
    }
}

#[test]
fn zz324_d_moving_template_id_return() {
    let body =
        "namespace legacy { template <class T> struct Box { T v; }; struct X { Box<int> get(); }; }
Box<int> X::get() { return {7}; }
int main() { return X{}.get().v - 7 + stays(); }
";
    probe("zz324_d", body, P, &["acme::X::get()"]);
}

#[test]
fn zz324_e_static_member_template_id() {
    let body = "template <class T> struct Box { T v; };
namespace legacy { struct X { static Box<int> b; static const StringRef c; }; }
Box<int> X::b{7};
const StringRef X::c = 7;
int main() { return X::b.v + X::c - 14 + stays(); }
";
    let (ok, image) =
        probe("zz324_e", body, P, &["Box<int> acme::X::b{7}", "const StringRef acme::X::c = 7"]);
    if ok {
        wrong_twin("zz324_e_init", body, P, &image, "acme::X::b{7}", "acme::X::b{8}");
    }
}

#[test]
fn zz324_f_call_and_compare_operators() {
    let body = "namespace legacy { struct X { StringRef operator()(int) const; bool operator==(const X&) const; }; }
StringRef X::operator()(int v) const { return v; }
bool X::operator==(const X&) const { return true; }
int main() { X x; return x(7) - 7 + !(x == x) + stays(); }
";
    probe(
        "zz324_f",
        body,
        P,
        &["StringRef acme::X::operator()(int v) const", "bool acme::X::operator==(const X&) const"],
    );
}

#[test]
fn zz324_g_class_template_member() {
    let body = "namespace legacy { template <class T> struct T1 { StringRef get(); static StringRef s; }; }
template <class T> StringRef T1<T>::get() { return 7; }
template <class T> StringRef T1<T>::s = 7;
int main() { return T1<int>{}.get() + T1<int>::s - 14 + stays(); }
";
    probe("zz324_g", body, P, &["acme::T1<T>::get()"]);
}

#[test]
fn zz324_h_nested_class_member() {
    let body = "namespace legacy { struct X { struct Inner { StringRef get(); }; }; }
StringRef X::Inner::get() { return 7; }
int main() { return X::Inner{}.get() - 7 + stays(); }
";
    probe("zz324_h", body, P, &["StringRef acme::X::Inner::get()"]);
}

/// Body lookup went through the class's namespace (legacy::helper(long)
/// hides ::helper(int)); after the move the directive puts both at global
/// scope and ::helper(int) wins. Unchanged body = behaviour change.
#[test]
fn zz324_i_body_lookup_through_class_namespace() {
    let body = "int helper(int) { return 7; }
namespace legacy { inline int helper(long) { return 0; } struct X { int get(); }; }
int X::get() { return helper(1); }
int main() { return X{}.get() + stays(); }
";
    probe("zz324_i", body, "stay legacy::stays\nstay legacy::helper", &[]);
}

/// Same, through a parameter type found in the class's namespace.
#[test]
fn zz324_j_param_type_lookup_through_class_namespace() {
    let body = "struct T { int v = 7; };
namespace legacy { struct T { int v = 0; }; struct X { int get(T); }; }
int X::get(T t) { return t.v; }
int main() { return X{}.get({}) + stays(); }
";
    probe("zz324_j", body, "stay legacy::stays\nstay legacy::T", &[]);
}

/// A staying `legacy::acme` reaches file scope through the directive, so
/// an unrooted `acme::X` would be ambiguous.
#[test]
fn zz324_k_new_root_shadowed_by_directive() {
    let body = "namespace legacy { namespace acme { inline int z() { return 0; } } struct X { StringRef get(); }; }
StringRef X::get() { return 7; }
int main() { return X{}.get() - 7 + stays() + legacy::acme::z(); }
";
    probe("zz324_k", body, "stay legacy::stays\nstay legacy::acme::z", &[]);
}

/// Wrong twin: member defined for the right class, return type changed in
/// both the declaration and definition (still compiles, exits 0).
#[test]
fn zz324_l_return_type_changed_twin() {
    let body = "namespace legacy { struct X { StringRef get(); }; }
StringRef X::get() { return 7; }
int main() { return X{}.get() - 7 + stays(); }
";
    let (ok, image) = probe("zz324_l", body, P, &["StringRef acme::X::get()"]);
    if ok {
        let changed = image
            .replace("struct X { StringRef get(); }", "struct X { long get(); }")
            .replace("StringRef acme::X::get()", "long acme::X::get()");
        wrong_twin("zz324_l_ret", body, P, &changed, "long get()", "long get()");
    }
}

/// The class itself found through a using-declaration (no directive).
#[test]
fn zz324_m_class_through_using_declaration() {
    let source = "int helper() { return 7; }
namespace legacy { inline int helper() { return 0; } struct X { int get(); }; }
using legacy::X;
int X::get() { return helper(); }
int main() { return X{}.get(); }
";
    let files = [("m.cpp", source)];
    let done = converge("zz324_m", &files, &one("m.cpp"), "stay legacy::helper");
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let exits = case_exits(&done, &["m.cpp"]);
    eprintln!(
        "zz324 zz324_m: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={:?}\n{image}",
        e.accepted, e.edited, e.clang_ok, e.verified, e.refusals
    );
    if e.accepted && e.edited && verify_target() && e.verified == Some(true) {
        assert_eq!(exits.0, exits.1, "WA");
    }
}

/// Existing trailing return plus a moving class in the trailing type, and a
/// builtin conversion with cv-ref qualifiers.
#[test]
fn zz324_n_trailing_moving_type_and_conversion() {
    let body = "namespace legacy { struct Y { int v = 7; }; struct X { auto get() const -> Y; explicit operator long() const; }; }
auto X::get() const -> Y { return {}; }
X::operator long() const { return 7; }
int main() { X x; return x.get().v + static_cast<int>(static_cast<long>(x)) - 14 + stays(); }
";
    probe("zz324_n", body, P, &["acme::X::get() const", "acme::X::operator long() const"]);
}

/// zz324_i with the staying overload in its own opening (no wrap).
#[test]
fn zz324_i2_body_lookup_split_openings() {
    let body = "int helper(int) { return 7; }
namespace legacy { inline int helper(long) { return 0; } }
namespace legacy { struct X { int get(); }; }
int X::get() { return helper(1); }
int main() { return X{}.get() + stays(); }
";
    probe("zz324_i2", body, "stay legacy::stays\nstay legacy::helper", &[]);
}

/// zz324_j with the staying type in its own opening.
#[test]
fn zz324_j2_param_type_split_openings() {
    let body = "struct T { int v = 7; };
namespace legacy { struct T { int v = 0; }; }
namespace legacy { struct X { int get(T); }; }
int X::get(T t) { return t.v; }
int main() { return X{}.get({}) + stays(); }
";
    probe("zz324_j2", body, "stay legacy::stays\nstay legacy::T", &[]);
}

/// Return type found through the class's namespace? No: a leading return
/// type is looked up at file scope. A trailing return type is looked up in
/// the class's scope and namespace: legacy::T (staying) hides ::T.
#[test]
fn zz324_j3_trailing_return_staying_type() {
    let body = "struct T { int v = 7; };
namespace legacy { struct T { int v = 0; }; }
namespace legacy { struct X { auto get() -> T; }; }
auto X::get() -> T { return {}; }
int main() { return X{}.get().v + stays(); }
";
    probe("zz324_j3", body, "stay legacy::stays\nstay legacy::T", &[]);
}

/// Another directive brings a namespace named like the new root to file scope.
#[test]
fn zz324_k2_new_root_shadow_from_other_directive() {
    let source = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
namespace legacy { struct X { StringRef get(); }; }
StringRef X::get() { return 7; }
int main() { return X{}.get() - 7 + stays() + other::acme::z(); }
";
    let dep = "using namespace legacy;
namespace other { namespace acme { inline int z() { return 0; } } }
using namespace other;
";
    let files = [("m.cpp", source), ("dep/lookup.h", dep)];
    let done = converge("zz324_k2", &files, &one("m.cpp"), P);
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let exits = case_exits(&done, &["m.cpp"]);
    eprintln!(
        "zz324 zz324_k2: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={:?}\n--- image ---\n{image}\n---",
        e.accepted, e.edited, e.clang_ok, e.verified, e.refusals
    );
    if e.accepted && e.edited && verify_target() && e.verified == Some(true) {
        assert!(e.clang_ok, "WA");
        assert_eq!(exits.0, exits.1, "WA");
    }
}

/// Nested namespace owner written through the directive.
#[test]
fn zz324_o_nested_namespace_owner() {
    let body = "namespace legacy { namespace detail { struct X { StringRef get(); }; } }
StringRef detail::X::get() { return 7; }
int main() { return detail::X{}.get() - 7 + stays(); }
";
    probe("zz324_o", body, P, &["acme::detail::X::get()"]);
}

/// Class written through a namespace alias.
#[test]
fn zz324_p_namespace_alias_qualifier() {
    let body = "namespace legacy { struct X { StringRef get(); }; }
namespace L = legacy;
StringRef L::X::get() { return 7; }
int main() { return L::X{}.get() - 7 + stays(); }
";
    probe("zz324_p", body, P, &[]);
}

/// Two classes in two moving openings; the member of the second is defined
/// between them.
#[test]
fn zz324_q_definition_between_openings() {
    let body = "namespace legacy { struct X { StringRef get(); }; }
StringRef X::get() { return 7; }
namespace legacy { struct Z { StringRef get(); }; }
StringRef Z::get() { return 0; }
int main() { return X{}.get() + Z{}.get() - 7 + stays(); }
";
    probe("zz324_q", body, P, &["StringRef acme::X::get()", "StringRef acme::Z::get()"]);
}

/// Pointer-to-member and reference returns, cv-qualified members.
#[test]
fn zz324_r_declarator_operators() {
    let body = "namespace legacy { struct X { int v = 7; StringRef *p(); const StringRef &r() const; StringRef X::*pm(); }; }
StringRef *X::p() { return &v; }
const StringRef &X::r() const { return v; }
StringRef X::*X::pm() { return &X::v; }
int main() { X x; return *x.p() + x.r() + (x.*(x.pm())) - 21 + stays(); }
";
    probe("zz324_r", body, P, &[]);
}

/// Pre-existing? A non-member pointer-to-member type at file scope.
#[test]
fn zz324_s_ptm_type_outside_member_declarator() {
    let body = "namespace legacy { struct X { int v = 7; }; }
StringRef X::*pm = &X::v;
int main() { X x; return (x.*pm) - 7 + stays(); }
";
    probe("zz324_s", body, P, &[]);
}

/// Pre-existing? A pointer-to-member return of a non-member function.
#[test]
fn zz324_t_ptm_return_of_free_function() {
    let body = "namespace legacy { struct X { int v = 7; }; }
StringRef X::*f() { return &X::v; }
int main() { X x; return (x.*f()) - 7 + stays(); }
";
    probe("zz324_t", body, P, &[]);
}
