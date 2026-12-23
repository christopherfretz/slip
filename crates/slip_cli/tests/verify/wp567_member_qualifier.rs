//! WP-567: the image an earlier migration wrote for `p->template X<…>::k()`.
use super::*;

/// `template` may not stand before a rooted qualifier ([expr.prim.id.qual]), and
/// Clang rejects the image. Kiln accepts it without a diagnostic, so verify
/// reads it as the same program: this records today's verdict, which must
/// become a failure at the Kiln pin that diagnoses the form.
#[test]
fn wp567_template_before_a_rooted_member_qualifier_is_accepted_today() {
    let fixture = Fixture::new("wp567-template-rooted");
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
    for (dir, accepted) in [("s", true), ("post", false)] {
        let mut clang = oracle::oracle().build();
        clang.current_dir(fixture.path(dir)).args(["-std=c++17", "-fsyntax-only", "main.cpp"]);
        let built = outcome(clang.output());
        assert_eq!(built.code() == Some(0), accepted, "{dir}: {built:?}");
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
    wp327_namespace_operands::assert_verified(&out, &report);
}
