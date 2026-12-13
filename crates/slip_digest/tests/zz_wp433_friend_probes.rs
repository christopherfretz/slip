//! WP-433 review probes: pattern friends whose two spellings name different
//! entities (clang 19 grants access to different classes or functions).
//! Each pair must not digest equal.

mod common;

use common::{Side, pairs};

fn must_differ(name: &str) {
    let dir = common::manifest().join("tests/zz_wp433_friend_probes").join(name);
    let a = common::digest_side(&dir, Side::A).unwrap_or_else(|e| panic!("{name}: {e}"));
    let b = common::digest_side(&dir, Side::B).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(
        pairs::judge_equal(&a, &b).is_err(),
        "{name}: the two spellings digest equal but name different entities"
    );
}

#[test]
fn zz_member_template_found_by_unqualified_friend() {
    must_differ("p1-member-template");
}

#[test]
fn zz_member_template_found_by_unqualified_friend_instantiated() {
    must_differ("p7-member-template-inst");
}

#[test]
fn zz_unqualified_friend_class_template_in_inline_namespace() {
    must_differ("p3-inline-ns-class-tmpl");
}

#[test]
fn zz_unqualified_friend_class_template_in_nested_namespace() {
    must_differ("p4-nested-ns-class-tmpl");
}

#[test]
fn zz_unqualified_plain_friend_in_inline_namespace() {
    must_differ("p6-inline-ns-plain-fn");
}
