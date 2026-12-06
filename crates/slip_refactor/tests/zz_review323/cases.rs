//! Review-323 probes: out-of-line member declarators of a moving class.
use super::{case_exits, converge, engine, engine_text, one};

const HEAD: &str = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
";

/// Runs one case; prints its outcome and holds the one invariant: an accepted,
/// verified image compiles and exits as the pre image does.
fn probe(tag: &str, body: &str, policy: &str) {
    let source = format!("{HEAD}{body}");
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge(tag, &files, &one("m.cpp"), policy);
    let e = engine(&done);
    let image = if e.edited { engine_text(&done, "m.cpp") } else { String::new() };
    let exits = case_exits(&done, &["m.cpp"]);
    let refusals: Vec<String> = e
        .refusals
        .iter()
        .map(|r| {
            let (reason, at) = r.split_once(' ').unwrap();
            let span = at.split_once('+').unwrap().1;
            let lo: usize = span.split_once("..").unwrap().0.parse().unwrap();
            let tail: String = source[lo..].chars().take(24).collect();
            format!("{reason} @{lo} `{}`", tail.replace('\n', "⏎"))
        })
        .collect();
    eprintln!(
        "ZZ323 {tag}: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={refusals:?}\nZZ323-IMAGE {tag}:\n{}\nZZ323-END",
        e.accepted, e.edited, e.clang_ok, e.verified, image
    );
    if e.accepted && e.verified == Some(true) {
        assert!(e.clang_ok, "{tag}: verify accepted an image clang rejects:\n{image}");
        assert_eq!(exits.0, exits.1, "{tag}: verified image exits differently:\n{image}");
    }
}

const P: &str = "stay legacy::stays";

#[test]
fn zz323_a_alias_return() {
    probe("zz323_a", "namespace legacy { struct X { StringRef get(); }; }\nStringRef X::get() { return 7; }\nint main() { return X{}.get() - 7 + stays(); }\n", P);
}
#[test]
fn zz323_b_trailing_return() {
    probe("zz323_b", "namespace legacy { struct X { auto get() -> StringRef; }; }\nauto X::get() -> StringRef { return 7; }\nint main() { return X{}.get() - 7 + stays(); }\n", P);
}
#[test]
fn zz323_c_nested_class_member() {
    probe("zz323_c", "namespace legacy { struct X { struct Inner { StringRef get(); }; }; }\nStringRef X::Inner::get() { return 7; }\nint main() { return X::Inner{}.get() - 7 + stays(); }\n", P);
}
#[test]
fn zz323_d_member_template() {
    probe("zz323_d", "namespace legacy { struct X { template <class T> StringRef get(T); }; }\ntemplate <class T> StringRef X::get(T t) { return 7 + t; }\nint main() { return X{}.get(0) - 7 + stays(); }\n", P);
}
#[test]
fn zz323_e_operator() {
    probe("zz323_e", "namespace legacy { struct X { StringRef operator+(int) const; }; }\nStringRef X::operator+(int v) const { return v; }\nint main() { return (X{} + 7) - 7 + stays(); }\n", P);
}
#[test]
fn zz323_f_conversion() {
    probe("zz323_f", "namespace legacy { struct X { operator StringRef() const; }; }\nX::operator StringRef() const { return 7; }\nint main() { return StringRef(X{}) - 7 + stays(); }\n", P);
}
#[test]
fn zz323_g_static_data_const() {
    probe("zz323_g", "namespace legacy { struct X { static const StringRef value; }; }\nconst StringRef X::value = 7;\nint main() { return X::value - 7 + stays(); }\n", P);
}
#[test]
fn zz323_h_ctor_dtor() {
    probe("zz323_h", "namespace legacy { struct X { int v; X(); ~X(); }; }\nX::X() : v(7) {}\nX::~X() {}\nint main() { return X{}.v - 7 + stays(); }\n", P);
}
#[test]
fn zz323_i_inside_reopened_namespace() {
    probe("zz323_i", "namespace legacy { struct X { StringRef get(); }; }\nnamespace legacy { StringRef X::get() { return 7; } }\nint main() { return X{}.get() - 7 + stays(); }\n", P);
}
#[test]
fn zz323_j_class_stays() {
    probe("zz323_j", "namespace legacy { struct Y { StringRef get(); }; }\nStringRef Y::get() { return 7; }\nint main() { return Y{}.get() - 7 + stays(); }\n", "stay legacy::stays\nstay legacy::Y");
}
#[test]
fn zz323_k_class_template_member() {
    probe("zz323_k", "namespace legacy { template <class T> struct X { StringRef get(); }; }\ntemplate <class T> StringRef X<T>::get() { return 7; }\nint main() { return X<int>{}.get() - 7 + stays(); }\n", P);
}
#[test]
fn zz323_l_variable_template_member() {
    probe("zz323_l", "namespace legacy { struct X { template <class T> static const StringRef v; }; }\ntemplate <class T> const StringRef X::v = 7;\nint main() { return X::v<int> - 7 + stays(); }\n", P);
}
#[test]
fn zz323_l2_variable_template_member_plain_type() {
    probe("zz323_l2", "namespace legacy { struct X { template <class T> static StringRef v; }; }\ntemplate <class T> StringRef X::v = 7;\nint main() { return X::v<int> - 7 + stays(); }\n", P);
}
#[test]
fn zz323_m_nested_namespace_function() {
    probe("zz323_m", "namespace legacy { namespace detail { StringRef f(); } }\nStringRef detail::f() { return 7; }\nint main() { return detail::f() - 7 + stays(); }\n", P);
}
#[test]
fn zz323_n_void_return() {
    probe("zz323_n", "namespace legacy { struct X { static int n; void set(); }; int X::n = 0; }\nvoid X::set() { n = 7; }\nint main() { X{}.set(); return X::n - 7 + stays(); }\n", P);
}
#[test]
fn zz323_o_explicit_specialization() {
    probe("zz323_o", "namespace legacy { struct X { template <class T> StringRef get(T); }; }\ntemplate <class T> StringRef X::get(T) { return 1; }\ntemplate <> StringRef X::get<int>(int) { return 7; }\nint main() { return X{}.get(0) - 7 + stays(); }\n", P);
}
#[test]
fn zz323_p_nested_class_def_after_type() {
    probe("zz323_p", "namespace legacy { struct X { struct Inner; enum E : int; }; }\nstruct X::Inner { int value = 7; };\nenum X::E : int { A = 7 };\nint main() { return X::Inner{}.value - X::A + stays(); }\n", P);
}
#[test]
fn zz323_q_nested_ns_static_member() {
    probe("zz323_q", "namespace legacy { namespace detail { struct X { static StringRef v; }; } }\nStringRef detail::X::v = 7;\nint main() { return detail::X::v - 7 + stays(); }\n", P);
}
#[test]
fn zz323_r_namespace_variable() {
    probe("zz323_r", "namespace legacy { namespace detail { extern StringRef v; } }\nStringRef detail::v = 7;\nint main() { return detail::v - 7 + stays(); }\n", P);
}

/// The directive in the owned file, not a dependency.
fn probe_owned(tag: &str, body: &str, policy: &str) {
    let source = format!("using StringRef = int;\nnamespace legacy {{ inline int stays() {{ return 0; }} }}\n{body}");
    let files = [("m.cpp", source.as_str())];
    let done = converge(tag, &files, &one("m.cpp"), policy);
    let e = engine(&done);
    let image = if e.edited { engine_text(&done, "m.cpp") } else { String::new() };
    let exits = case_exits(&done, &["m.cpp"]);
    eprintln!(
        "ZZ323 {tag}: accepted={} edited={} clang_ok={} verified={:?} exits={exits:?} refusals={:?}\nZZ323-IMAGE {tag}:\n{}\nZZ323-END",
        e.accepted, e.edited, e.clang_ok, e.verified, e.refusals, image
    );
    if e.accepted && e.verified == Some(true) {
        assert!(e.clang_ok, "{tag}: verify accepted an image clang rejects:\n{image}");
        assert_eq!(exits.0, exits.1, "{tag}: verified image exits differently:\n{image}");
    }
}

#[test]
fn zz323_s_owned_directive_mover() {
    probe_owned("zz323_s", "namespace legacy { struct X { StringRef get(); }; }\nusing namespace legacy;\nStringRef X::get() { return 7; }\nint main() { return X{}.get() - 7 + stays(); }\n", P);
}
#[test]
fn zz323_t_owned_directive_stayer() {
    probe_owned("zz323_t", "namespace legacy { struct Y { StringRef get(); }; struct X { int v = 7; }; }\nusing namespace legacy;\nStringRef Y::get() { return X{}.v; }\nint main() { return Y{}.get() - 7 + stays(); }\n", "stay legacy::stays\nstay legacy::Y");
}
#[test]
fn zz323_u_stayer_dep_directive_mover_type() {
    probe("zz323_u", "namespace legacy { struct R { int v = 7; }; struct Y { R get(); }; }\nR Y::get() { return R{}; }\nint main() { return Y{}.get().v - 7 + stays(); }\n", "stay legacy::stays\nstay legacy::Y");
}

const VFS: &str = "template <class T> struct Box { T v; };
namespace legacy { namespace vfs { struct X { int v = 7; }; Box<int> f(); int g(); } }
using namespace legacy;
";

/// The VirtualFileSystem.cpp shape: a staying namespace function of a
/// namespace that also holds a mover, defined through the directive.
#[test]
fn zz323_v_stayer_ns_function_template_id_return() {
    probe_owned("zz323_v", &format!("{VFS}Box<int> vfs::f() {{ return {{vfs::X{{}}.v}}; }}\nint vfs::g() {{ return 0; }}\nint main() {{ return vfs::f().v - 7 + vfs::g() + stays(); }}\n"), "stay legacy::stays\nstay legacy::vfs::f\nstay legacy::vfs::g");
}

#[test]
fn zz323_w_stayer_member_alias_return() {
    probe_owned("zz323_w", "namespace legacy { namespace vfs { struct X { int v = 7; }; struct Y { StringRef get(); }; } }\nusing namespace legacy;\nStringRef vfs::Y::get() { return vfs::X{}.v; }\nint main() { return vfs::Y{}.get() - 7 + stays(); }\n", "stay legacy::stays\nstay legacy::vfs::Y");
}

/// As v, with an unqualified use of a top-level mover so the plan adds a
/// directive for the moved part (`using namespace ::acme;`).
#[test]
fn zz323_v2_stayer_ns_function_after_added_directive() {
    probe_owned("zz323_v2", "template <class T> struct Box { T v; };
namespace legacy { struct Z { int v = 0; }; namespace vfs { struct X { int v = 7; }; Box<int> f(); int g(); } }
using namespace legacy;
int z() { return Z{}.v; }
Box<int> vfs::f() { return {vfs::X{}.v}; }
StringRef vfs::g() { return 0; }
int main() { return vfs::f().v - 7 + vfs::g() + z() + stays(); }
", "stay legacy::stays\nstay legacy::vfs::f\nstay legacy::vfs::g");
}
