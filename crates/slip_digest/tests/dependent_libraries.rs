//! WP-270 round 2 (the coordinator's ruling on Kiln WP-4111):
//! `kiln_ast::ast::Ast` `dependent_libraries` is `unsupported`
//! (`spec/digest-kinds.md` §10.9). On ELF clang writes the libraries
//! `#pragma comment(lib, "...")` names into `.deplibs` and lld honours
//! them, so a pair whose images drop, add or change such a pragma links
//! differently. No declaration holds the list, so `<order>` is
//! indeterminate with cause `Ast/dependent_libraries` whenever the list is
//! non-empty, and such a pair is never equal. An empty list in both images
//! changes nothing.
//!
//! The `indeterminate` runner judges side A only, so this test judges both
//! sides of each pair and the pair itself, both ways round where only one
//! side has the pragma (a pragma dropped by the image, and one added).

mod common;

use common::{Digested, Side, digest_side, pairs::judge_equal};
use slip_digest::Cause;

/// The cause `<order>` carries.
const CAUSE: Cause = Cause::Unsupported("Ast/dependent_libraries");

/// Both sides of the pair test `tests/<rel>`.
fn sides(rel: &str) -> (Digested, Digested) {
    let dir = common::manifest().join("tests").join(rel);
    let a = digest_side(&dir, Side::A).unwrap_or_else(|e| panic!("{rel}, side A: {e}"));
    let b = digest_side(&dir, Side::B).unwrap_or_else(|e| panic!("{rel}, side B: {e}"));
    (a, b)
}

/// The names of the units of `d` flagged indeterminate, with their causes.
fn flagged(d: &Digested) -> Vec<(String, Option<Cause>)> {
    let mut out: Vec<_> = d
        .units
        .values()
        .flatten()
        .filter(|u| u.flags & 1 != 0)
        .map(|u| (u.name.clone(), u.cause))
        .collect();
    out.sort();
    out
}

/// What a side with a non-empty list has flagged: `<order>` alone.
fn refused() -> Vec<(String, Option<Cause>)> {
    vec![("<order>".to_owned(), Some(CAUSE))]
}

/// The pair is not equal, and names the cause.
fn not_equal(rel: &str, a: &Digested, b: &Digested) {
    let e = judge_equal(a, b).err().unwrap_or_else(|| panic!("{rel}: the pair judged equal"));
    assert!(e.contains("unsupported Ast/dependent_libraries"), "{rel}: {e}");
}

#[test]
fn wp270_same_pragma_in_both_images_is_indeterminate() {
    let rel = "indeterminate/Ast/dependent_libraries";
    let (a, b) = sides(rel);
    assert_eq!(flagged(&a), refused(), "{rel}, side A");
    assert_eq!(flagged(&b), refused(), "{rel}, side B");
    not_equal(rel, &a, &b);
}

#[test]
fn wp270_pragma_dropped_or_added_by_the_image_is_indeterminate() {
    let rel = "indeterminate/_/wp270-dependent-libraries-dropped";
    let (a, b) = sides(rel);
    assert_eq!(flagged(&a), refused(), "{rel}, side A");
    assert_eq!(flagged(&b), Vec::new(), "{rel}, side B");
    // Dropped by the image (A is the original), and added by it (B is).
    not_equal(rel, &a, &b);
    not_equal(rel, &b, &a);
}

#[test]
fn wp270_library_name_changed_by_the_image_is_indeterminate() {
    let rel = "indeterminate/_/wp270-dependent-libraries-renamed";
    let (a, b) = sides(rel);
    assert_eq!(flagged(&a), refused(), "{rel}, side A");
    assert_eq!(flagged(&b), refused(), "{rel}, side B");
    not_equal(rel, &a, &b);
}

#[test]
fn wp270_no_pragma_verifies_as_before() {
    let rel = "equal/_/wp270-dependent-libraries-none";
    let (a, b) = sides(rel);
    assert_eq!(flagged(&a), Vec::new(), "{rel}, side A");
    assert_eq!(flagged(&b), Vec::new(), "{rel}, side B");
    judge_equal(&a, &b).unwrap_or_else(|e| panic!("{rel}: {e}"));
}

/// Checks both sides of a WP-279 variant fixture and asserts the pair is not
/// equal in either direction (`A -> B` and `B -> A`), naming the cause.
fn assert_variant(rel: &str, a_flagged: bool, b_flagged: bool) {
    let (a, b) = sides(rel);
    let want = |p: bool| if p { refused() } else { Vec::new() };
    assert_eq!(flagged(&a), want(a_flagged), "{rel}, side A");
    assert_eq!(flagged(&b), want(b_flagged), "{rel}, side B");
    not_equal(rel, &a, &b);
    not_equal(rel, &b, &a);
}

#[test]
fn wp279_pragma_in_included_header_is_indeterminate() {
    assert_variant("indeterminate/_/wp279-dependent-libraries-header", true, true);
}

#[test]
fn wp279_pragma_dropped_in_included_header_is_indeterminate() {
    assert_variant("indeterminate/_/wp279-dependent-libraries-header-dropped", true, false);
}

#[test]
fn wp279_pragma_from_macro_is_indeterminate() {
    assert_variant("indeterminate/_/wp279-dependent-libraries-macro", true, false);
}

#[test]
fn wp279_pragma_library_name_through_macro_is_indeterminate() {
    assert_variant("indeterminate/_/wp279-dependent-libraries-macro-lib-name", true, true);
}

#[test]
fn wp279_two_pragmas_reordered_is_indeterminate() {
    assert_variant("indeterminate/_/wp279-dependent-libraries-reordered", true, true);
}

#[test]
fn wp279_duplicate_pragma_is_indeterminate() {
    assert_variant("indeterminate/_/wp279-dependent-libraries-duplicate", true, true);
}

#[test]
fn wp279_pragma_added_by_image_is_indeterminate() {
    assert_variant("dependent_libraries/wp279-added", false, true);
}

#[test]
fn wp279_skipped_pragma_control_is_equal() {
    let rel = "equal/_/wp279-dependent-libraries-skipped";
    let (a, b) = sides(rel);
    assert_eq!(flagged(&a), Vec::new(), "{rel}, side A");
    assert_eq!(flagged(&b), Vec::new(), "{rel}, side B");
    judge_equal(&a, &b).unwrap_or_else(|e| panic!("{rel}: {e}"));
}
