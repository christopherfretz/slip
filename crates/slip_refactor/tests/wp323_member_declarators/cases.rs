use super::{
    BlockDisposition, Done, case_exits, clang_image_exit, converge, engine, engine_text,
    link_pair_dirs, link_pair_policy, one, pair_verify, test_root, verify_cli, verify_target,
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
    // GCC rejects a class head with a leading `::` (WP-677).
    assert!(image.contains("struct acme::X::Inner"), "{image}");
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
) -> Done {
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
    done
}

/// The paired directive makes the short declarator ambiguous. Kiln certifies
/// each full, unrooted qualifier in the actual W1 image.
#[test]
fn wp329_staying_namespace_functions_use_the_split_projection() {
    assert_wrapped_declarators(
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
        &["Box<int> legacy::vfs::f()", "StringRef legacy::vfs::g()"],
    );
}

/// An independent U1 retarget lies outside Kiln's added-directive projection,
/// so the short declarator is not certified through the paired route. WP-351:
/// mover pins cannot make it unambiguous while `using namespace ::acme;` is
/// written, so the pair on its route is not written; the directive stays
/// whole and the declarator keeps its spelling. Before, the plan stayed
/// refused at every round.
#[test]
fn wp329_retained_declarator_with_a_retargeted_directive_unpairs_its_route() {
    let source = format!(
        "{HEADER}template <class T> struct Box {{ T v; }};
namespace legacy {{ namespace only {{ int witness() {{ return 0; }} }} }}
using namespace legacy::only;
namespace legacy {{ struct Z {{ int v = 0; }}; namespace vfs {{ struct X {{ int v = 7; }}; Box<int> f(); }} }}
using namespace legacy;
int z() {{ return Z{{}}.v; }}
Box<int> vfs::f() {{ return {{vfs::X{{}}.v}}; }}
int main() {{ return vfs::f().v - 7 + z() + stays() + witness(); }}
"
    );
    let files = [("m.cpp", source.as_str())];
    let done = converge(
        "wp329_retarget_outside_projection",
        &files,
        &one("m.cpp"),
        "stay legacy::stays\nstay legacy::vfs::f",
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok && e.refusals.is_empty(), "{}", done.summary());
    assert!(done.dispositions("m.cpp").contains(&BlockDisposition::Mixed), "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("using namespace acme::only;\n"), "{image}");
    assert!(image.contains("\nusing namespace legacy;\nint z()"), "{image}");
    assert!(!image.contains("using namespace ::acme;"), "{image}");
    assert!(image.contains("\nBox<int> vfs::f() {"), "{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        // The whole directive no longer nominates the part that moves: verify
        // reports that nomination, as it does for any directive left unpaired.
        let Some((verify_cli::Outcome::Rejected(rejection), _)) =
            &e.shared.as_ref().unwrap().outcome
        else {
            panic!("expected verify to report the unpaired directive: {}", done.summary());
        };
        let findings: Vec<&str> = rejection
            .lines
            .iter()
            .filter(|l| l.starts_with("finding "))
            .map(String::as_str)
            .collect();
        assert!(!findings.is_empty(), "{}", done.summary());
        assert!(findings.iter().all(|l| l.contains("<using_directive legacy")), "{findings:?}");
    }
}

/// The declarator is certified without a paired route. The alias goes with the
/// moved segment and names `acme::vfs`: verify lists it and accepts it by outcome.
#[test]
fn wp329_wrapped_retained_declarator_without_paired_route_uses_full_path() {
    let source = "#include \"lookup.h\"
#include \"visibility.h\"
Box<int> route::f() { return {7}; }
int main() { return route::f().value - 7 + stays(); }
";
    let declarations = "#pragma once
template<class T> struct Box { T value; };
namespace legacy {
int outside() { return 0; }
int stays() { return 0; }
namespace vfs {
int moving() { return 0; }
Box<int> f();
}
namespace route = vfs;
}
";
    let directive = "using namespace legacy;\n";
    let files = [("m.cpp", source), ("lookup.h", declarations), ("dep/visibility.h", directive)];
    let done = converge(
        "wp328_wrapped_retained_without_paired_route",
        &files,
        &one("m.cpp"),
        "stay legacy::vfs::f\nstay legacy::stays",
    );
    assert!(done.dispositions("lookup.h").contains(&BlockDisposition::Mixed), "{}", done.summary());
    assert!(done.stays("legacy::vfs::f()"), "{}", done.summary());
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{}", done.summary());
    assert!(run.refusals.is_empty(), "{}", done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    assert_eq!(engine_text(&done, "dep/visibility.h"), directive);
    assert!(!engine_text(&done, "lookup.h").contains("using namespace"));
    assert_eq!(
        engine_text(&done, "m.cpp"),
        source
            .replacen("route::f", "legacy::vfs::f", 1)
            .replace("return route::f", "return ::legacy::vfs::f")
    );
    if verify_target() {
        let Some((verify_cli::Outcome::Rejected(rejection), _)) =
            &run.shared.as_ref().unwrap().outcome
        else {
            panic!("expected verify to list the alias: {}", done.summary());
        };
        assert_eq!(
            rejection.lines,
            [
                "finding changed 1 legacy::route",
                "observers mismatch=1 verified_by_outcome=1",
                "verdict not_verified",
                "verified_by_outcome m.cpp keys=1"
            ]
        );
    }
}

/// WP-328: the exact-site proof must prevent the rooted template-id glue.
/// The hand-written image exercises the verifier even after rendering is fixed.
#[test]
fn wp328_verify_does_not_accept_a_glued_retained_declarator() {
    const TAG: &str = "wp328_glued_retained_declarator";
    const POLICY: &str = "stay legacy::vfs::f";
    let subject = "template<class T> struct Box { T v; };
namespace legacy { namespace vfs { Box<int> f(); } }
namespace legacy { struct Z { int v = 0; }; }
using namespace legacy;
Box<int> vfs::f() { return {7}; }
int main() { return vfs::f().v - 7 + Z{}.v; }
";
    let image = "template<class T> struct Box { T v; };
namespace legacy { namespace vfs { Box<int> f(); } }
namespace acme { struct Z { int v = 0; }; }
using namespace legacy;
using namespace ::acme;
Box<int> ::legacy::vfs::f() { return {7}; }
int main() { return legacy::vfs::f().v - 7 + Z{}.v; }
";
    let root = test_root(TAG);
    let obs = one("m.cpp");
    let pair: super::LinkPair<'_> = (TAG, &[("m.cpp", subject)], &[("m.cpp", image)], &["m.cpp"]);
    let (pre, post) = link_pair_dirs(&root, &pair);
    assert_eq!(clang_image_exit(&pre, &root.join("pre_objects"), &obs), Some(0));
    assert_eq!(clang_image_exit(&post, &root.join("post_objects"), &obs), None);
    if verify_target() {
        let outcome = pair_verify(&root, TAG, pair.3, POLICY);
        let Some(verify_cli::Outcome::Rejected(rejection)) = outcome else {
            panic!("expected the verifier to reject the glued declarator: {outcome:?}");
        };
        assert!(
            rejection.lines.iter().any(|line| line == "observers not_parsed=1"),
            "{:?}",
            rejection.lines,
        );
        assert_eq!(rejection.lines.last().map(String::as_str), Some("verdict not_verified"));
    }
    let fixed = image.replacen("Box<int> ::legacy::vfs", "Box<int> legacy::vfs", 1);
    std::fs::write(post.join("m.cpp"), fixed).unwrap();
    assert_eq!(clang_image_exit(&post, &root.join("correct_objects"), &obs), Some(0));
}

fn assert_retained_declarators(
    tag: &str,
    body: &str,
    policy: &str,
    spellings: &[&str],
    clang_ok: bool,
) -> Done {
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
    done
}

fn assert_wrapped_declarators(tag: &str, body: &str, policy: &str, spellings: &[&str]) {
    let done = assert_retained_declarators(tag, body, policy, spellings, true);
    assert!(done.dispositions("m.cpp").contains(&BlockDisposition::Mixed), "{}", done.summary());
    assert_eq!(engine(&done).pin_none, 0, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains("using namespace legacy; using namespace ::acme;"), "{image}");
}

/// These cases exercise declarators with a W1 wrap and an added U1 directive.
#[test]
fn wp323_retained_declarator_boundaries() {
    const FUNCTIONS: &str = "stay legacy::stays\nstay legacy::vfs::f";
    const VARIABLES: &str = "stay legacy::stays\nstay legacy::vfs::v\nstay legacy::vfs::w";
    for (tag, types, declarations, definitions, main, policy, spellings) in [
        (
            "wp323_retained_template_id_type",
            "template <class T> struct Box { T v; };",
            "Box<int> f();",
            "Box<int> vfs::f() { return {vfs::X{}.v}; }",
            "return vfs::f().v - 7 + z() + stays();",
            FUNCTIONS,
            &["Box<int> legacy::vfs::f()"][..],
        ),
        (
            "wp323_retained_qualified_type",
            "namespace res { using Value = int; }",
            "res::Value f();",
            "res::Value vfs::f() { return vfs::X{}.v; }",
            "return vfs::f() - 7 + z() + stays();",
            FUNCTIONS,
            &["res::Value legacy::vfs::f()"],
        ),
        (
            "wp323_retained_variables",
            "template <class T> struct Box { T v; };",
            "extern StringRef v; extern Box<int> w;",
            "StringRef vfs::v = 7;\nBox<int> vfs::w{vfs::X{}.v};",
            "return vfs::v + vfs::w.v - 14 + z() + stays();",
            VARIABLES,
            &["StringRef legacy::vfs::v =", "Box<int> legacy::vfs::w{"],
        ),
        (
            "wp323_retained_pointer_result",
            "",
            "StringRef *f();",
            "static int n = 7;\nStringRef *vfs::f() { return &n; }",
            "return *vfs::f() - 7 + z() + stays();",
            FUNCTIONS,
            &["StringRef *::legacy::vfs::f()"],
        ),
        (
            "wp323_retained_void_result",
            "",
            "void f(int&);",
            "void vfs::f(int& n) { n = 7; }",
            "int n = 0; vfs::f(n); return n - 7 + z() + stays();",
            FUNCTIONS,
            &["void ::legacy::vfs::f(int& n)"],
        ),
        (
            "wp323_retained_reference_result",
            "",
            "StringRef &f();",
            "static int n = 7;\nStringRef &vfs::f() { return n; }",
            "return vfs::f() - 7 + z() + stays();",
            FUNCTIONS,
            &["StringRef &::legacy::vfs::f()"],
        ),
    ] {
        let body = retained_declarator_body(types, declarations, definitions, main);
        assert_wrapped_declarators(tag, &body, policy, spellings);
    }
}

fn retained_declarator_body(
    types: &str,
    declarations: &str,
    definitions: &str,
    main: &str,
) -> String {
    format!(
        "{types}\nnamespace legacy {{ struct Z {{ int v = 0; }}; namespace vfs {{ struct X {{ int v = 7; }}; {declarations} }} }}\n\
         using namespace legacy;\nint z() {{ return Z{{}}.v; }}\n{definitions}\nint main() {{ {main} }}\n"
    )
}

#[test]
fn wp328_additional_retained_declarator_boundaries() {
    const FUNCTIONS: &str = "stay legacy::stays\nstay legacy::vfs::f";
    const MEMBERS: &str = "stay legacy::stays\nstay legacy::vfs::Y";
    for (tag, types, declarations, definitions, main, policy, spellings) in [
        // Re-check 3 of WP-323, s6 and s8.
        (
            "wp328_retained_nested_template_result",
            "template <class T> struct Box { T v; };",
            "Box<Box<int>> f();",
            "Box<Box<int>> vfs::f() { return {{7}}; }",
            "return vfs::f().v.v - 7 + z() + stays();",
            FUNCTIONS,
            &["Box<Box<int>> legacy::vfs::f()"][..],
        ),
        (
            "wp328_retained_trailing_result",
            "template <class T> struct Box { T v; };",
            "auto f() -> Box<int>;",
            "auto vfs::f() -> Box<int> { return {7}; }",
            "return vfs::f().v - 7 + z() + stays();",
            FUNCTIONS,
            &["auto ::legacy::vfs::f() ->"],
        ),
        // Re-check 3 of WP-323, s9 and s10. The retained view includes
        // the class owner in both the method and the static-data case.
        (
            "wp328_retained_class_method",
            "",
            "struct Y { StringRef get(); };",
            "StringRef vfs::Y::get() { return 7; }",
            "return vfs::Y{}.get() - 7 + z() + stays();",
            MEMBERS,
            &["StringRef legacy::vfs::Y::get()"],
        ),
        (
            "wp328_retained_static_data_member",
            "",
            "struct Y { static StringRef s; };",
            "StringRef vfs::Y::s = 7;",
            "return vfs::Y::s - 7 + z() + stays();",
            MEMBERS,
            &["StringRef legacy::vfs::Y::s ="],
        ),
    ] {
        let body = retained_declarator_body(types, declarations, definitions, main);
        assert_wrapped_declarators(tag, &body, policy, spellings);
    }
}

/// WP-4694 and WP-4697 cover whole openings. The two `vfs` openings
/// deliberately land on opposite sides, so the added directive invalidates
/// the original relative declarator even though no block needs a wrap.
#[test]
fn wp328_whole_opening_retained_declarators() {
    const FUNCTION: &str = "stay legacy::stays\nstay legacy::vfs::f";
    const VARIABLE: &str = "stay legacy::stays\nstay legacy::vfs::v";
    const CLASS: &str = "stay legacy::stays\nstay legacy::vfs::Y";
    for (tag, declarations, definition, result, policy, spelling) in [
        (
            "wp328_whole_namespace_function",
            "Box<int> f();",
            "Box<int> vfs::f() { return {7}; }",
            "vfs::f().v",
            FUNCTION,
            "Box<int> legacy::vfs::f()",
        ),
        (
            "wp328_whole_namespace_variable",
            "extern StringRef v;",
            "StringRef vfs::v = 7;",
            "vfs::v",
            VARIABLE,
            "StringRef legacy::vfs::v = 7",
        ),
        (
            "wp328_whole_class_method",
            "struct Y { StringRef get(); };",
            "StringRef vfs::Y::get() { return 7; }",
            "vfs::Y{}.get()",
            CLASS,
            "StringRef legacy::vfs::Y::get()",
        ),
        (
            "wp328_whole_static_data_member",
            "struct Y { static StringRef s; };",
            "StringRef vfs::Y::s = 7;",
            "vfs::Y::s",
            CLASS,
            "StringRef legacy::vfs::Y::s = 7",
        ),
        (
            "wp328_whole_pointer_result",
            "StringRef *f();",
            "static int n = 7; StringRef *vfs::f() { return &n; }",
            "*vfs::f()",
            FUNCTION,
            "StringRef *::legacy::vfs::f()",
        ),
    ] {
        let body = format!(
            "template<class T> struct Box {{ T v; }};\n\
             namespace legacy {{ namespace vfs {{ {declarations} }} }}\n\
             namespace legacy {{ struct Z {{ int n = 0; }}; }}\n\
             namespace legacy {{ namespace vfs {{ struct M {{ int n = 3; }}; }} }}\n\
             using namespace legacy;\n\
             {definition}\n\
             int main() {{ return {result} - 7 + vfs::M{{}}.n - 3 + Z{{}}.n + stays(); }}\n"
        );
        let done = assert_retained_declarators(tag, &body, policy, &[spelling], true);
        let dispositions = done.dispositions("m.cpp");
        assert!(dispositions.contains(&BlockDisposition::AllMovers), "{}", done.summary());
        assert!(dispositions.contains(&BlockDisposition::AllStayers), "{}", done.summary());
        assert!(!dispositions.contains(&BlockDisposition::Mixed), "{}", done.summary());
        let image = engine_text(&done, "m.cpp");
        assert!(image.contains("using namespace legacy; using namespace ::acme;"), "{image}");
    }
}

#[test]
fn wp328_parenthesizes_when_an_added_directive_hides_the_unrooted_path() {
    let done = assert_retained_declarators(
        "wp328_parenthesizes_with_nested_legacy",
        "template<class T> struct Box { T v; };
namespace legacy { namespace vfs { Box<int> f(); } }
namespace legacy {
struct Z { int n = 0; };
namespace vfs { struct M { int n = 3; }; }
namespace legacy { namespace vfs { struct D {}; } }
}
using namespace legacy;
Box<int> vfs::f() { return {7}; }
int main() { return vfs::f().v - 7 + vfs::M{}.n - 3 + Z{}.n + stays(); }
",
        "stay legacy::stays\nstay legacy::vfs::f",
        &["using namespace ::acme;", "Box<int> (::legacy::vfs::f)()"],
        true,
    );
    assert!(!done.dispositions("m.cpp").contains(&BlockDisposition::Mixed), "{}", done.summary());
}

fn assert_moving_declarator_moves(tag: &str, body: &str, expected: &str) {
    let source = format!("{HEADER}#include \"lookup.h\"\n{body}");
    let files = [("m.cpp", source.as_str()), ("dep/lookup.h", "using namespace legacy;\n")];
    let done = converge(tag, &files, &one("m.cpp"), "stay legacy::stays");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "m.cpp");
    assert!(image.contains(expected), "missing {expected}:\n{image}");
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

#[test]
fn wp323_moving_namespace_function_uses_split_declarator_certification() {
    assert_moving_declarator_moves(
        "wp323_moving_namespace_function",
        "namespace legacy { namespace detail { StringRef f(); } }
StringRef detail::f() { return 7; }
int main() { return detail::f() - 7 + stays(); }
",
        "StringRef acme::detail::f() { return 7; }",
    );
}

#[test]
fn wp323_moving_namespace_variable_uses_split_declarator_certification() {
    assert_moving_declarator_moves(
        "wp323_moving_namespace_variable",
        "namespace legacy { namespace detail { extern StringRef v; } }
StringRef detail::v = 7;
int main() { return detail::v - 7 + stays(); }
",
        "StringRef acme::detail::v = 7;",
    );
}

#[test]
fn wp323_named_type_specifiers_use_split_declarator_certification() {
    for (tag, body, expected) in [
        (
            "wp323_qualified_result_type",
            "namespace result { using Value = int; }
namespace legacy { namespace detail { result::Value f(); } }
result::Value detail::f() { return 7; }
int main() { return detail::f() - 7 + stays(); }
",
            "result::Value acme::detail::f() { return 7; }",
        ),
        (
            "wp323_const_named_type",
            "namespace legacy { namespace detail { extern const StringRef v; } }
const StringRef detail::v = 7;
int main() { return detail::v - 7 + stays(); }
",
            "const StringRef acme::detail::v = 7;",
        ),
        (
            "wp323_variable_template_declarator",
            "namespace legacy { namespace detail { template <class T> extern StringRef v; } }
template <class T> StringRef detail::v = 7;
int main() { return detail::v<int> - 7 + stays(); }
",
            "template <class T> StringRef acme::detail::v = 7;",
        ),
    ] {
        assert_moving_declarator_moves(tag, body, expected);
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
