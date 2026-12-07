use super::{
    case_exits, converge, engine, engine_text, link_pair_policy, one, pair_verify, verify_cli,
    verify_target,
};

const HEADER: &str = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
";
const PREFIX: &str = "using StringRef = int;
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
namespace legacy { struct X { StringRef get(); }; }
";

#[test]
fn wp324_member_declarator_uses_the_certified_unrooted_path() {
    let source = format!(
        "{PREFIX}StringRef X::get() {{ return 7; }}\n\
         int main() {{ return X{{}}.get() - 7 + stays(); }}\n"
    );
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge("wp324_member_unrooted", &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("StringRef acme::X::get()"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }

    // Keep the admitted declarator and change what the method returns.
    // The declaration spelling certificate is local to the declarator-id.
    assert_eq!(image.matches("return 7;").count(), 1);
    let wrong = image.replace("return 7;", "return 8;");
    let root = e.dir.parent().unwrap();
    let post = [("m.cpp", wrong.as_str())];
    let tag = "wp324_wrong_member_body";
    let policy = "stay legacy::stays";
    let (_, pre_exit, post_exit) =
        link_pair_policy(root, &(tag, &files, &post, &["m.cpp"]), policy);
    assert_eq!((pre_exit, post_exit), (Some(0), Some(1)));
    if verify_target() {
        let outcome = pair_verify(root, tag, &["m.cpp"], policy);
        let Some(verify_cli::Outcome::Rejected(rejection)) = outcome else {
            panic!("expected rejection of the changed member body: {outcome:?}");
        };
        assert_eq!(
            rejection.lines,
            ["finding changed 1 legacy::X::get()", "observers mismatch=1", "verdict not_verified"],
        );
    }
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
fn wp324_static_data_declarator_uses_the_certified_unrooted_path() {
    let source = "using Value = int;
namespace legacy { inline int stays() { return 0; } }
#include \"lookup.h\"
namespace legacy { struct X { static Value value; }; }
Value X::value = 7;
int main() { return X::value - 7 + stays(); }
";
    let files = [("m.cpp", source), ("dep/lookup.h", "using namespace legacy;\n")];
    let done =
        converge("wp324_static_member_unrooted", &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("Value acme::X::value = 7;"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

/// WP-4688 certifies the class qualifier. The existing return form and
/// the constructor, destructor and conversion names stay in their slots.
#[test]
fn wp324_member_definitions_keep_their_return_forms() {
    let source = format!(
        "{HEADER}#include \"lookup.h\"
namespace legacy {{ struct X {{
    int value;
    X();
    ~X();
    void reset();
    auto get() const -> StringRef;
    operator int() const;
}}; }}
X::X() : value(0) {{}}
X::~X() {{}}
void X::reset() {{ value = 7; }}
auto X::get() const -> StringRef {{ return value; }}
X::operator int() const {{ return value; }}
int main() {{ X x; x.reset(); return x.get() + static_cast<int>(x) - 14 + stays(); }}
"
    );
    let done = converge(
        "wp324_member_return_forms",
        &[("m.cpp", &source), ("dep/lookup.h", "using namespace legacy;\n")],
        &one("m.cpp"),
        "stay legacy::stays",
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    for form in [
        "acme::X::X() : value(0)",
        "acme::X::~X()",
        "void acme::X::reset()",
        "auto acme::X::get() const -> StringRef",
        "acme::X::operator int() const",
    ] {
        assert!(image.contains(form), "missing {form}:\n{image}");
    }
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

/// The certificate for an unrooted class qualifier does not cover lookup
/// in a conversion type-id (Kiln WP-4692).
#[test]
fn wp324_conversion_to_class_type_still_needs_lookup_evidence() {
    assert_declarator_refusal(
        "wp324_conversion_to_class_type",
        "struct Result { int value; };
namespace legacy { struct X { operator Result() const; }; }
X::operator Result() const { return {7}; }
int main() { return static_cast<Result>(X{}).value - 7 + stays(); }
",
        "stay legacy::stays",
        true,
        &[("X::operator Result", 1)],
    );
}

/// WP-4688 certifies the class prefix and preserves the member operator-id.
#[test]
fn wp324_member_operator_keeps_its_declarator_id() {
    let source = format!(
        "{HEADER}#include \"lookup.h\"
namespace legacy {{ struct X {{ StringRef operator+(int) const; }}; }}
StringRef X::operator+(int v) const {{ return v; }}
int main() {{ return (X{{}} + 7) - 7 + stays(); }}
"
    );
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done =
        converge("wp324_member_operator_declarator", &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("StringRef acme::X::operator+(int v) const"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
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
/// Kiln WP-4694 will certify the boundary; WP-4697 will supply the retained view.
#[test]
fn wp323_staying_namespace_functions_reject_the_glued_image() {
    assert_retained_declarators(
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
        &["Box<int> ::legacy::vfs::f()", "StringRef ::legacy::vfs::g()"],
        false,
    );
}

fn assert_retained_declarators(
    tag: &str,
    body: &str,
    policy: &str,
    spellings: &[&str],
    clang_ok: bool,
) {
    let source = format!("{HEADER}{body}");
    let done = converge(tag, &[("m.cpp", &source)], &one("m.cpp"), policy);
    let run = engine(&done);
    assert!(run.accepted && run.edited, "{}", done.summary());
    assert!(run.refusals.is_empty(), "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    for spelling in spellings {
        assert!(image.contains(spelling), "missing {spelling:?}:\n{image}");
    }
    assert_eq!(run.clang_ok, clang_ok, "{}", done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), clang_ok.then_some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(clang_ok), "{}", done.summary());
        if !clang_ok {
            let Some((verify_cli::Outcome::Rejected(rejection), _)) =
                &run.shared.as_ref().unwrap().outcome
            else {
                panic!("expected verify to reject the glued declarator: {}", done.summary());
            };
            assert!(
                rejection.lines.iter().any(|line| line == "observers not_parsed=1"),
                "{tag}: {:?}",
                rejection.lines,
            );
            assert_eq!(rejection.lines.last().map(String::as_str), Some("verdict not_verified"));
        }
    }
}

/// WP-4694 will replace the glue cases with certified declarator forms.
#[test]
fn wp323_retained_declarator_boundaries() {
    const FUNCTIONS: &str = "stay legacy::stays\nstay legacy::vfs::f";
    const VARIABLES: &str = "stay legacy::stays\nstay legacy::vfs::v\nstay legacy::vfs::w";
    const POINT: &str =
        "namespace legacy { struct Z { int v = 0; }; namespace vfs { struct X { int v = 7; };";
    const DIRECTIVE: &str = "using namespace legacy;\nint z() { return Z{}.v; }";
    for (tag, types, declarations, definitions, main, policy, spellings, ok) in [
        (
            "wp323_retained_template_id_type",
            "template <class T> struct Box { T v; };",
            "Box<int> f();",
            "Box<int> vfs::f() { return {vfs::X{}.v}; }",
            "return vfs::f().v - 7 + z() + stays();",
            FUNCTIONS,
            &["Box<int> ::legacy::vfs::f()"][..],
            false,
        ),
        (
            "wp323_retained_qualified_type",
            "namespace res { using Value = int; }",
            "res::Value f();",
            "res::Value vfs::f() { return vfs::X{}.v; }",
            "return vfs::f() - 7 + z() + stays();",
            FUNCTIONS,
            &["res::Value ::legacy::vfs::f()"],
            false,
        ),
        (
            "wp323_retained_variables",
            "template <class T> struct Box { T v; };",
            "extern StringRef v; extern Box<int> w;",
            "StringRef vfs::v = 7;\nBox<int> vfs::w{vfs::X{}.v};",
            "return vfs::v + vfs::w.v - 14 + z() + stays();",
            VARIABLES,
            &["StringRef ::legacy::vfs::v = 7", "Box<int> ::legacy::vfs::w{"],
            false,
        ),
        (
            "wp323_retained_pointer_result",
            "",
            "StringRef *f();",
            "static int n = 7;\nStringRef *vfs::f() { return &n; }",
            "return *vfs::f() - 7 + z() + stays();",
            FUNCTIONS,
            &["StringRef *::legacy::vfs::f()"],
            true,
        ),
        (
            "wp323_retained_void_result",
            "",
            "void f(int&);",
            "void vfs::f(int& n) { n = 7; }",
            "int n = 0; vfs::f(n); return n - 7 + z() + stays();",
            FUNCTIONS,
            &["void ::legacy::vfs::f(int& n)"],
            true,
        ),
        (
            "wp323_retained_reference_result",
            "",
            "StringRef &f();",
            "static int n = 7;\nStringRef &vfs::f() { return n; }",
            "return vfs::f() - 7 + z() + stays();",
            FUNCTIONS,
            &["StringRef &::legacy::vfs::f()"],
            true,
        ),
    ] {
        let body = format!(
            "{types}\n{POINT} {declarations} }} }}\n{DIRECTIVE}\n{definitions}\nint main() {{ {main} }}\n"
        );
        assert_retained_declarators(tag, &body, policy, spellings, ok);
    }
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

#[test]
fn known_limit_qualified_friend_after_template_id_needs_site_certificate() {
    // A friend's Elaborated row does not reach the retained declarator query.
    let source = format!(
        "{HEADER}template<class T> struct Box {{ T v; }};\n\
         namespace legacy {{ namespace vfs {{ Box<int> f() {{ return {{7}}; }} }} }}\n\
         namespace legacy {{ struct Z {{ int n = 0; }}; }}\n\
         namespace legacy {{ namespace vfs {{ struct M {{ int n = 3; }}; }} }}\n\
         using namespace legacy;\n\
         struct F {{ friend Box<int> vfs::f(); }};\n\
         int main() {{ return vfs::f().v - 7 + vfs::M{{}}.n - 3 + Z{{}}.n + stays(); }}\n"
    );
    let done = converge(
        "qualified_friend_after_template_id",
        &[("m.cpp", &source)],
        &one("m.cpp"),
        "stay legacy::stays\nstay legacy::vfs::f",
    );
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let bad_declarator = "friend Box<int> ::legacy::vfs::f()";
    assert_eq!(image.matches(bad_declarator).count(), 1, "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), None));
    if verify_target() {
        assert_eq!(e.verified, Some(false), "{}", done.summary());
    }

    let corrected = image.replace(bad_declarator, "friend Box<int> legacy::vfs::f()");
    let tag = "qualified_friend_unrooted_control";
    let pre = [("m.cpp", source.as_str())];
    let post = [("m.cpp", corrected.as_str())];
    let root = e.dir.parent().unwrap();
    let policy = "stay legacy::stays\nstay legacy::vfs::f";
    let (_, pre_exit, post_exit) = link_pair_policy(root, &(tag, &pre, &post, &["m.cpp"]), policy);
    assert_eq!((pre_exit, post_exit), (Some(0), Some(0)));
    if verify_target() {
        let outcome = pair_verify(root, tag, &["m.cpp"], policy);
        assert!(matches!(outcome, Some(verify_cli::Outcome::Verified)), "{outcome:?}");
    }
}
