use super::{case_exits, converge, engine, engine_text, one, verify_target};

const HEADER: &str = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
";
const PREFIX: &str = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
namespace legacy { struct X { StringRef get(); }; }
";

#[test]
fn wp323_new_rooted_member_declarator_needs_in_place_evidence() {
    let source = format!(
        "{PREFIX}StringRef X::get() {{ return 7; }}\n\
         int main() {{ return X{{}}.get() - 7 + stays(); }}\n"
    );
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done =
        converge("wp323_member_without_placement", &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    let lo = source.find("X::get").unwrap();
    assert_eq!(
        e.refusals,
        [format!("declarator_placement_unknown m.cpp+{lo}..{}", lo + 1)],
        "{}",
        done.summary(),
    );
    assert_eq!(case_exits(&done, &["m.cpp"]).0, Some(0));
}

#[test]
fn wp323_written_namespace_can_reroot_without_a_new_leading_qualifier() {
    let source = format!(
        "{PREFIX}StringRef legacy::X::get() {{ return 7; }}\n\
         int main() {{ return legacy::X{{}}.get() - 7 + stays(); }}\n"
    );
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge("wp323_member_reroot", &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("StringRef acme::X::get()"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

#[test]
fn wp323_static_data_declarator_needs_in_place_evidence() {
    let source = "using Value = int;
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
namespace legacy { struct X { static Value value; }; }
Value X::value = 7;
int main() { return X::value - 7 + stays(); }
";
    let files = [("m.cpp", source), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge(
        "wp323_static_member_without_placement",
        &files,
        &one("m.cpp"),
        "stay legacy::stays",
    );
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    let lo = source.find("X::value").unwrap();
    assert_eq!(
        e.refusals,
        [format!("declarator_placement_unknown m.cpp+{lo}..{}", lo + 1)],
        "{}",
        done.summary(),
    );
    assert_eq!(case_exits(&done, &["m.cpp"]).0, Some(0));
}

#[test]
fn wp323_nested_class_definition_can_gain_a_leading_qualifier() {
    let source = "namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
namespace legacy { struct X { struct Inner; }; }
struct X::Inner { int value = 7; };
int main() { return X::Inner{}.value - 7 + stays(); }
";
    let files = [("m.cpp", source), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge("wp323_nested_class", &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("struct ::acme::X::Inner"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

fn assert_declarator_refusal(
    tag: &str,
    body: &str,
    policy: &str,
    from_dependency: bool,
    declarators: &[(&str, usize)],
) {
    let include = if from_dependency { "#include \"lookup.h\"\n" } else { "" };
    let source = format!("{HEADER}{include}{body}");
    let mut files = vec![("m.cpp", source.as_str())];
    if from_dependency {
        files.push(("dep/lookup.h", "using namespace legacy;\n"));
    }
    let done = converge(tag, &files, &one("m.cpp"), policy);
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    let expected: Vec<_> = declarators
        .iter()
        .map(|(written, len)| {
            let lo = source.find(written).unwrap();
            format!("declarator_placement_unknown m.cpp+{lo}..{}", lo + len)
        })
        .collect();
    assert_eq!(e.refusals, expected, "{}", done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]).0, Some(0));
}

/// The stayer's retained namespace is one half of the directive's split image.
#[test]
fn wp323_staying_namespace_functions_need_exact_declarator_placement() {
    assert_declarator_refusal(
        "wp323_staying_namespace_functions",
        "template <class T> struct Box { T v; };
namespace legacy { struct Z { int v = 0; }; namespace vfs { struct X { int v = 7; }; Box<int> f(); int g(); } }
using namespace legacy;
int z() { return Z{}.v; }
Box<int> vfs::f() { return {vfs::X{}.v}; }
StringRef vfs::g() { return 0; }
int main() { return vfs::f().v - 7 + vfs::g() + z() + stays(); }
",
        "stay legacy::stays\nstay legacy::vfs::f\nstay legacy::vfs::g",
        false,
        &[("vfs::f() {", 6), ("vfs::g() {", 6)],
    );
}

#[test]
fn wp323_moving_namespace_function_needs_exact_declarator_placement() {
    assert_declarator_refusal(
        "wp323_moving_namespace_function",
        "namespace legacy { namespace detail { StringRef f(); } }
StringRef detail::f() { return 7; }
int main() { return detail::f() - 7 + stays(); }
",
        "stay legacy::stays",
        true,
        &[("detail::f() {", 9)],
    );
}

#[test]
fn wp323_moving_namespace_variable_needs_exact_declarator_placement() {
    assert_declarator_refusal(
        "wp323_moving_namespace_variable",
        "namespace legacy { namespace detail { extern StringRef v; } }
StringRef detail::v = 7;
int main() { return detail::v - 7 + stays(); }
",
        "stay legacy::stays",
        true,
        &[("detail::v =", 9)],
    );
}

#[test]
fn wp323_named_type_specifiers_need_declarator_evidence() {
    for (tag, body, declarator) in [
        (
            "wp323_qualified_result_type",
            "namespace result { using Value = int; }
namespace legacy { namespace detail { result::Value f(); } }
result::Value detail::f() { return 7; }
int main() { return detail::f() - 7 + stays(); }
",
            ("detail::f() {", 9),
        ),
        (
            "wp323_const_named_type",
            "namespace legacy { namespace detail { extern const StringRef v; } }
const StringRef detail::v = 7;
int main() { return detail::v - 7 + stays(); }
",
            ("detail::v =", 9),
        ),
        (
            "wp323_operator_declarator",
            "namespace legacy { struct X { StringRef operator+(int) const; }; }
StringRef X::operator+(int v) const { return v; }
int main() { return (X{} + 7) - 7 + stays(); }
",
            ("X::operator+", 1),
        ),
        (
            "wp323_variable_template_declarator",
            "namespace legacy { namespace detail { template <class T> extern StringRef v; } }
template <class T> StringRef detail::v = 7;
int main() { return detail::v<int> - 7 + stays(); }
",
            ("detail::v =", 9),
        ),
    ] {
        assert_declarator_refusal(tag, body, "stay legacy::stays", true, &[declarator]);
    }
}

#[test]
fn wp323_pointer_and_reference_declarators_use_the_exact_namespace_query() {
    let source = format!(
        "{HEADER}#include \"lookup.h\"
namespace legacy {{ namespace detail {{ StringRef* f(); StringRef& g(); }} }}
static int n = 7;
StringRef *detail::f() {{ return &n; }}
StringRef &detail::g() {{ return n; }}
int main() {{ return *detail::f() + detail::g() - 14 + stays(); }}
"
    );
    let done = converge(
        "wp323_pointer_and_reference",
        &[("m.cpp", &source), ("dep/lookup.h", "using namespace legacy;\n")],
        &one("m.cpp"),
        "stay legacy::stays",
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("StringRef *::acme::detail::f()"), "{image}");
    assert!(image.contains("StringRef &::acme::detail::g()"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

#[test]
fn wp323_declarator_inside_a_reopened_namespace_stays_relative() {
    let source = format!(
        "{HEADER}#include \"lookup.h\"
namespace legacy {{ struct X {{ StringRef get(); }}; }}
namespace legacy {{ StringRef X::get() {{ return 7; }} }}
int main() {{ return X{{}}.get() - 7 + stays(); }}
"
    );
    let done = converge(
        "wp323_declarator_inside_reopening",
        &[("m.cpp", &source), ("dep/lookup.h", "using namespace legacy;\n")],
        &one("m.cpp"),
        "stay legacy::stays",
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("namespace acme { StringRef X::get()"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}
