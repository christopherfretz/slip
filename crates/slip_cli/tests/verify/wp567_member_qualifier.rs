//! WP-567: the image an earlier migration wrote for `p->template X<…>::k()`.
use super::*;

/// `template` may not stand before a rooted qualifier ([expr.prim.id.qual]), and
/// Clang rejects the image. Kiln diagnoses the form (WP-5530), so verify does not
/// parse the image and accepts nothing of it.
#[test]
fn wp567_template_before_a_rooted_member_qualifier_is_not_parsed() {
    for standard in ["c++17", "c++20", "c++23"] {
        template_before_a_rooted_member_qualifier(standard);
    }
}

fn template_before_a_rooted_member_qualifier(standard: &str) {
    let fixture = Fixture::new(&format!("wp567-template-rooted-{standard}"));
    fixture.both(
        "dep.h",
        "namespace legacy {\n\
         template <class> struct X { static int k() { return 1; } };\n\
         struct Y {};\n}\n\
         struct Own : legacy::X<legacy::Y> { using Arg = legacy::Y; };\n",
    );
    let pre = "#include \"dep.h\"\n\
        namespace legacy { template <class T> int f(T *p) \
        { return p->template X<typename T::Arg>::k(); } }\n\
        int main() { Own s; return legacy::f(&s) - 1; }\n";
    let post = pre
        .replacen("namespace legacy", "namespace acme", 1)
        .replacen("template X<", "template ::legacy::X<", 1)
        .replacen("legacy::f", "acme::f", 1);
    fixture.write("s/main.cpp", pre);
    fixture.write("post/main.cpp", &post);
    fixture.db(&["main.cpp"]);
    let std = format!("-std={standard}");
    let commands = std::fs::read_to_string(fixture.path("cdb.json")).unwrap();
    fixture.write("cdb.json", &commands.replace("-std=c++17", &std));
    for (dir, accepted) in [("s", true), ("post", false)] {
        let mut clang = oracle::oracle().compile();
        clang.current_dir(fixture.path(dir)).args([&std, "-fsyntax-only", "main.cpp"]);
        let built = run_bounded(clang);
        assert_eq!(built.code() == Some(0), accepted, "{standard} {dir}: {built:?}");
    }
    let plan = fixture.parse();
    fixture.write("relocation.txt", "relocate legacy => :: acme\n");
    let mut paths = Vec::new();
    let mut args = image(&fixture, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let declared = declare(&fixture, &plan, "relocation.txt", &declaration);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl", "--locate", "16"]);
    let (out, report) = fixture.verify_report(&plan, &args);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 0, 1, 0, 0, 0], "{standard}: {out:?}");
    assert!(out.stderr.contains("main.cpp:2:70: expected unqualified-id"), "{standard}: {out:?}");
}
