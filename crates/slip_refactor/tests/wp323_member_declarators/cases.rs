use super::{case_exits, converge, engine, engine_text, one, verify_target};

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
        [format!("member_declarator_placement_unknown m.cpp+{lo}..{}", lo + 1)],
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
        [format!("member_declarator_placement_unknown m.cpp+{lo}..{}", lo + 1)],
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
