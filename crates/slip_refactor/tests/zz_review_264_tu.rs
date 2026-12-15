// Review probe: the unnamed-namespace companion fixture
// (`wp426_unnamed_namespace_verifies_both_relative_directive_companions`) at
// translation-unit scope, the shape of lib/Support's SlowDynamicAPInt.cpp,
// Signals.cpp and Program.cpp (`using namespace llvm; using namespace detail;`).

fn zz_review_264_tu_case(tag: &str, stay: &str) {
    const HEADER: &str = "namespace legacy {\n\
        namespace detail {\n\
        inline int keep() { return 1; }\n\
        inline int lift() { return 2; }\n\
        }\n\
        inline int root() { return 3; }\n\
        }\n";
    const SOURCE: &str = "#include \"scope.h\"\n\
        using namespace legacy;\n\
        using namespace detail;\n\
        int use_both() { return keep() + lift() + root(); }\n\
        int main() { return use_both() - 6; }\n";
    let done = converge(
        tag,
        &[("scope.h", HEADER), ("SlowDynamicAPInt.cpp", SOURCE)],
        &one("SlowDynamicAPInt.cpp"),
        stay,
    );
    let image = engine_text(&done, "SlowDynamicAPInt.cpp");
    eprintln!("{tag} image:\n{image}");
    assert_t1_verified(tag, &done, &["SlowDynamicAPInt.cpp"]);
}

#[test]
fn zz_review_264_tu_scope_relative_companions_with_stay() {
    zz_review_264_tu_case("zz-264-tu-stay", "stay legacy::detail::keep()\n");
}

#[test]
fn zz_review_264_tu_scope_relative_companions_stay_root() {
    zz_review_264_tu_case("zz-264-tu-stay-root", "stay legacy::root()\n");
}
