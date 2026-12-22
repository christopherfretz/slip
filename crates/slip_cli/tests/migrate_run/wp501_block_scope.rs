//! WP-501. A namespace entity can have its first declaration in a block.
//! The opening moves its text even when the block has no spelling edit.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const BLOCK_FIRST: &str = "#pragma once\nnamespace legacy { inline int w() { int t(); return t(); } inline int t() { return 0; } }\n";
const CALL: &str = "#include \"s.h\"\nint main() { return legacy::w(); }\n";

fn moved(tag: &str, header: &str, source: &str, count: u64) {
    let root = test_root(&format!("wp501-{tag}"));
    let result = run_with_options(&root, "10", source, "", &[("s.h", header)], &["--site-ladders"]);
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let expected = header.lines().nth(1).unwrap().replacen("legacy", "acme", 1);
    assert!(patch.lines().any(|line| line.strip_prefix('+') == Some(expected.as_str())), "{patch}");
    wp495_census::check(&result, count, 0, 100.0, &[]);
    let census = result.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "unexplained"), Some(0), "{census:?}");
    assert!(rows(census, "rows").is_empty());
    assert!(rows(report(&result), "moved_without_span").is_empty(), "{patch}");
}

#[test]
fn wp501_block_scope_first_function_moves_with_the_opening() {
    moved("block-first", BLOCK_FIRST, CALL, 2);
}

#[test]
fn wp501_block_scope_first_function_beside_a_member_definition() {
    moved(
        "block-member-def",
        "#pragma once\nnamespace legacy { struct A { void m(); }; inline int w() { int t(); return t(); } inline int t() { return 0; } }\n",
        "#include \"s.h\"\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); return legacy::w(); }\n",
        3,
    );
}

#[test]
fn wp501_block_scope_writer_named_in_a_qualified_friend() {
    moved(
        "block-friend",
        BLOCK_FIRST,
        "#include \"s.h\"\nclass C { friend int legacy::w(); };\nint main() { return legacy::w(); }\n",
        2,
    );
}

#[test]
fn wp501_block_scope_function_redeclared_in_a_qualified_definition() {
    moved(
        "block-qualified",
        "#pragma once\nnamespace legacy { void w(); int t(); inline int t() { return 0; } }\n",
        "#include \"s.h\"\nvoid legacy::w() { int t(); (void)t(); }\nint main() { legacy::w(); return legacy::t(); }\n",
        2,
    );
}

#[test]
fn wp501_block_scope_extern_redeclared_in_a_qualified_member_definition() {
    moved(
        "block-qualified-member",
        "#pragma once\nnamespace legacy { extern int v; struct A { void m(); }; inline int v = 0; }\n",
        "#include \"s.h\"\nvoid legacy::A::m() { extern int v; v = 1; }\nint main() { legacy::A a; a.m(); return legacy::v - 1; }\n",
        2,
    );
}

#[test]
fn wp501_block_scope_first_extern_moves_with_the_opening() {
    moved(
        "block-extern",
        "#pragma once\nnamespace legacy { inline int w() { extern int v; return v; } inline int v = 0; }\n",
        CALL,
        2,
    );
}
