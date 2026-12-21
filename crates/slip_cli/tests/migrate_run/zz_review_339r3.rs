//! Review probes, round 3: a declaration at block scope inside a qualified
//! out-of-line definition (a block-scope tie, not a friend tie).
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

fn report(tag: &str, header: &str, src: &str) {
    let root = test_root(&format!("zz339r3-{tag}"));
    let s = run_with_options(&root, "10", src, "", &[("s.h", header)], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let census = get_field(&s, "stayer_census").cloned();
    let stop = get_str(&s, "stop_reason").map(str::to_owned);
    let missing = rows(get_field(&rows(&s, "rounds")[0], "site_ladders").unwrap(), "moved_without_span");
    eprintln!("ZZ {tag}: stop={stop:?} census={census:?} moved_without_span={missing:?}\n{patch}");
    assert!(missing.is_empty(), "{tag}: {missing:?}");
    // The image moves every declaration of every entity: no stayer.
    let census = census.unwrap();
    assert_eq!(get_u64(&census, "unexplained"), Some(0), "{tag}: {census:?}");
    assert_eq!(get_u64(&census, "stayers"), Some(0), "{tag}: {census:?}");
}

#[test]
fn zz339r3_block_scope_redeclaration_in_a_qualified_definition() {
    report(
        "block-fn",
        "#pragma once\nnamespace legacy { void w(); int t(); inline int t() { return 0; } }\n",
        "#include \"s.h\"\nvoid legacy::w() { int t(); (void)t(); }\nint main() { legacy::w(); return legacy::t(); }\n",
    );
}

#[test]
fn zz339r3_block_scope_extern_variable_in_a_qualified_member_definition() {
    report(
        "block-member",
        "#pragma once\nnamespace legacy { extern int v; struct A { void m(); }; inline int v = 0; }\n",
        "#include \"s.h\"\nvoid legacy::A::m() { extern int v; v = 1; }\nint main() { legacy::A a; a.m(); return legacy::v - 1; }\n",
    );
}

#[test]
fn zz339r3_block_scope_tie_whose_writer_is_a_qualified_friend_elsewhere() {
    report(
        "block-friend",
        "#pragma once\nnamespace legacy { inline int w() { int t(); return t(); } inline int t() { return 0; } }\n",
        "#include \"s.h\"\nclass C { friend int legacy::w(); };\nint main() { return legacy::w(); }\n",
    );
}

#[test]
fn zz339r3_block_scope_redeclaration_inside_the_opening() {
    // Control: no file outside the opening.
    report(
        "block-in-opening",
        "#pragma once\nnamespace legacy { inline int w() { int t(); return t(); } inline int t() { return 0; } }\n",
        "#include \"s.h\"\nint main() { return legacy::w(); }\n",
    );
}

#[test]
fn zz339r3_block_scope_redeclaration_inside_the_opening_with_a_member_definition() {
    report(
        "block-member-def",
        "#pragma once\nnamespace legacy { struct A { void m(); }; inline int w() { int t(); return t(); } inline int t() { return 0; } }\n",
        "#include \"s.h\"\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); return legacy::w(); }\n",
    );
}
