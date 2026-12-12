use super::{
    BlockDisposition, case_exits, clang_image_exit, converge, engine, engine_text, link_pair_dirs,
    one, oracle, pair_verify, test_root, verify_cli, verify_target,
};

const MIXED_POLICY: &str = "stay legacy::vfs::f\nstay legacy::stays";
const MAIN: &str = "#include \"lookup.h\"
using namespace legacy;
Box<int> vfs::f() { return {7}; }
int main() { return vfs::f().value - 7 + outside() + stays(); }
";
const HEADER: &str = "#pragma once
template<class T> struct Box { T value; };
namespace legacy {
int outside() { return 0; }
int stays() { return 0; }
namespace vfs {
int moving() { return 0; }
Box<int> f();
}
}
";

/// The WP-4710 VFS reduction has a retained declaration and a moved
/// definition in one nested opening. The added directive exposes both views.
#[test]
fn wp329_split_opening_retains_the_exact_declarator() {
    let files = [("main.cpp", MAIN), ("lookup.h", HEADER)];
    let done = converge("wp329_split_opening", &files, &one("main.cpp"), MIXED_POLICY);
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{}", done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    assert!(done.dispositions("lookup.h").contains(&BlockDisposition::Mixed), "{}", done.summary());
    assert!(done.stays("legacy::vfs::f()"), "{}", done.summary());
    let source = engine_text(&done, "main.cpp");
    let header = engine_text(&done, "lookup.h");
    assert!(source.contains("using namespace ::acme;\nBox<int> legacy::vfs::f()"), "{source}");
    assert!(header.contains("namespace acme {\nnamespace vfs {\nint moving()"), "{header}");
    assert!(header.contains("namespace legacy { namespace vfs { Box<int> f(); }}"), "{header}");
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }

    let root = test_root("wp329_split_opening_declarator_forms");
    let certified = "Box<int> legacy::vfs::f()";
    assert_eq!(source.matches(certified).count(), 1, "{source}");
    // The typed replay covers two alternate valid declarator forms and
    // two wrong forms with the same mixed header and added directive.
    for (tag, declarator, valid) in [
        ("wp329_short_ambiguous", "Box<int> vfs::f()", false),
        ("wp329_rooted_glue", "Box<int> ::legacy::vfs::f()", false),
        ("wp329_parenthesized", "Box<int> (::legacy::vfs::f)()", true),
        ("wp329_trailing", "auto ::legacy::vfs::f() -> Box<int>", true),
    ] {
        let changed = source.replacen(certified, declarator, 1);
        let post = [("main.cpp", changed.as_str()), ("lookup.h", header.as_str())];
        let pair = (tag, files.as_slice(), post.as_slice(), &["main.cpp"][..]);
        let (pre, post) = link_pair_dirs(&root, &pair);
        let obs = one("main.cpp");
        assert_eq!(clang_image_exit(&pre, &root.join(format!("{tag}_pre_obj")), &obs), Some(0));
        assert_eq!(
            clang_image_exit(&post, &root.join(format!("{tag}_post_obj")), &obs),
            valid.then_some(0),
            "{tag}\n{changed}",
        );
        if verify_target() {
            let outcome = pair_verify(&root, tag, pair.3, MIXED_POLICY);
            if valid {
                assert!(
                    matches!(outcome, Some(verify_cli::Outcome::Verified)),
                    "{tag}: {outcome:?}"
                );
            } else {
                let Some(verify_cli::Outcome::Rejected(rejection)) = outcome else {
                    panic!("{tag}: the verifier must reject this image, got {outcome:?}");
                };
                assert!(
                    rejection.lines.iter().any(|line| line == "observers not_parsed=1"),
                    "{tag}: {:?}",
                    rejection.lines
                );
                assert_eq!(
                    rejection.lines.last().map(String::as_str),
                    Some("verdict not_verified")
                );
            }
        }
    }
}

/// The paired directive and the wrap lead share byte 120 in the pre-image.
/// The emitted directive is the last declaration of the moved segment.
#[test]
fn wp329_directive_at_wrap_boundary_ends_the_previous_segment() {
    let source = "namespace legacy {
namespace vfs {
int moving() { return 0; }
int staying() { return 0; }
}
using namespace legacy::vfs;int read() { return moving() + staying(); }
int other() { return moving() + staying(); }
}
int main() { return legacy::read() + legacy::other(); }
";
    assert_eq!(source.find("int read"), Some(120));
    let done = converge(
        "wp329_same_offset",
        &[("main.cpp", source)],
        &one("main.cpp"),
        "stay legacy::read\nstay legacy::vfs::staying",
    );
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{}", done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let image = engine_text(&done, "main.cpp");
    assert!(
        image.contains("using namespace ::acme::vfs; } namespace legacy { int read()"),
        "{image}"
    );
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// A paired directive at the wrap lead must be assigned to the preceding
/// segment for the retained declarator's exact-site query in the same TU.
#[test]
fn wp329_retained_declarator_uses_paired_directive_boundary() {
    let source = "template<class T> struct Box { T value; };
namespace legacy {
int outside() { return 0; }
namespace vfs {
int moving() { return 0; }
int staying() { return 0; }
Box<int> g();
}
using namespace legacy::vfs;int read() { return moving() + staying(); }
int other() { return moving() + staying(); }
}
using namespace legacy;
Box<int> vfs::g() { return {7}; }
int main() { return vfs::g().value - 7 + legacy::read() + legacy::other() + outside(); }
";
    assert_eq!(source.find("int read"), Some(205));
    let done = converge(
        "wp329_retained_pair_boundary",
        &[("main.cpp", source)],
        &one("main.cpp"),
        "stay legacy::read\nstay legacy::vfs::staying\nstay legacy::vfs::g",
    );
    let run = engine(&done);
    assert!(
        run.accepted && run.edited && run.clang_ok,
        "engine refusals: {:?}\n{}",
        run.refusals,
        done.summary(),
    );
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let image = engine_text(&done, "main.cpp");
    let expected = "template<class T> struct Box { T value; };
namespace acme {
int outside() { return 0; }
namespace vfs {
int moving() { return 0; }
}} namespace legacy { namespace vfs { int staying() { return 0; }
Box<int> g(); }} namespace acme { namespace vfs {
}
using namespace legacy::vfs; using namespace ::acme::vfs; } namespace legacy { int read() { return ::acme::vfs::moving() + ::legacy::vfs::staying(); } } namespace acme {
int other() { return moving() + staying(); }
}
using namespace legacy; using namespace ::acme;
Box<int> legacy::vfs::g() { return {7}; }
int main() { return legacy::vfs::g().value - 7 + legacy::read() + acme::other() + outside(); }
";
    // WP-405: Kiln certifies `staying()` as written in `acme::other` (the
    // paired directive reaches it) and `legacy::vfs::g()` relative in `main`;
    // main wrote both rooted.
    assert_eq!(image, expected);
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// A C-linkage block can redeclare a retained namespace function or variable
/// without a written qualifier. Main preserved the exact definition and
/// verified the image (internal and external C++ definitions as controls).
/// WP-405: Kiln, at this pin, certifies the literal operator's return type in
/// the projection, so the image is as main's.
#[test]
fn wp329_certified_c_linkage_redeclarations_reach_verify() {
    let cases = [
        (
            "c_linkage_variable",
            r#"extern "C" { extern int c_var; }"#,
            "legacy::c_var",
            r#"extern "C" { int c_var = 1; }"#,
        ),
        (
            "c_linkage_function_block",
            r#"extern "C" int c_fn(int);"#,
            "legacy::c_fn(1)",
            "extern \"C\" {\nint c_fn(int x) { return x; }\n}",
        ),
        (
            "c_linkage_unnamed_namespace",
            r#"extern "C" int c_fn(int);"#,
            "legacy::c_fn(1)",
            r#"namespace { extern "C" int c_fn(int x) { return x; } }"#,
        ),
        (
            "c_linkage_nested",
            r#"extern "C" int c_fn(int);"#,
            "legacy::c_fn(1)",
            "extern \"C\" {\nextern \"C\" {\nint c_fn(int x) { return x; }\n}\n}",
        ),
        (
            "c_linkage_nested_in_cpp",
            r#"extern "C" int c_fn(int);"#,
            "legacy::c_fn(1)",
            r#"extern "C++" { extern "C" int c_fn(int x) { return x; } }"#,
        ),
        (
            "c_linkage_void_function",
            r#"extern "C" void c_fn(int);"#,
            "(legacy::c_fn(1), 0)",
            r#"namespace { extern "C" void c_fn(int) {} }"#,
        ),
        (
            "internal_file_scope_function",
            "int c_fn(int);",
            "legacy::c_fn(1)",
            "static int c_fn(int x) { return x; }\nint local() { return c_fn(1); }",
        ),
        (
            "external_file_scope_function",
            "int c_fn(int);",
            "legacy::c_fn(1)",
            "int c_fn(int x) { return 2 * x; }\nint local() { return c_fn(1); }",
        ),
    ];
    for (tag, decl, use_expr, definition) in cases {
        let main = format!(
            r#"#include "dep/dep.h"
namespace legacy {{
struct M {{
  unsigned long long v;
}};
{decl}
namespace literals {{
constexpr M operator""_m(unsigned long long v) {{ return {{v}}; }}
}}
}}
using namespace legacy::literals;
static_assert((5_m).v == 5);
inline int k() {{ return {use_expr}; }}
{definition}
"#
        );
        let dep = format!("#pragma once\nnamespace legacy {{\n{decl}\n}}\n");
        let tag = format!("wp329_{tag}");
        let done = converge(&tag, &[("a.cpp", &main), ("dep/dep.h", &dep)], &one("a.cpp"), "");
        let run = engine(&done);
        assert_eq!(run.pin_none, 0, "{tag}: {:?}\n{}", run.refusals, done.summary());
        assert!(run.accepted && run.edited && run.clang_ok, "{tag}: {}", done.summary());
        assert!(done.dispositions("a.cpp").contains(&BlockDisposition::Mixed), "{tag}");
        let image = engine_text(&done, "a.cpp");
        assert!(image.ends_with(&format!("{definition}\n")), "{tag}:\n{image}");
        let pre = oracle::oracle()
            .compile()
            .args(["-std=c++20", "-fsyntax-only"])
            .arg(done.fx.tree.root().join("a.cpp"))
            .output()
            .unwrap();
        assert!(pre.status.success(), "{tag}: {}", String::from_utf8_lossy(&pre.stderr));
        if verify_target() {
            let verdict = &run.shared.as_ref().unwrap().outcome.as_ref().unwrap().0;
            match verdict {
                verify_cli::Outcome::Verified => {}
                verify_cli::Outcome::Rejected(rejection) => {
                    assert!(
                        rejection.lines.iter().any(|l| l == "observers verified=1"),
                        "{tag}: {verdict:?}"
                    );
                }
                verify_cli::Outcome::Failed(_) => panic!("{tag}: {verdict:?}"),
            }
        }
    }
}
