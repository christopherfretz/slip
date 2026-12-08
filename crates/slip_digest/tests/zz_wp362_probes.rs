//! Review probes for WP-362 (Kiln WP-4869, `TemplateTables::dependent_member_found`).
//! Each pair was checked with clang 19 (values in the fixtures' comments).

mod common;

use common::pairs;

fn dir(slug: &str) -> std::path::PathBuf {
    common::manifest().join("tests/zz_wp362").join(slug)
}

/// The owner and the size of the found set are the same; the second element
/// is another overload (`U::fn(int)` against `U::fn(long)`): clang 8 against 9.
#[test]
fn zz_wp362_found_set_other_overload_same_size_differs() {
    pairs::differ(&dir("own-overload-order")).unwrap();
}

/// A same-profile `decltype` whose found sets differ (the shape Kiln's
/// `exact_map_equiv` leaves open until WP-4920) differs in Slip's digest.
#[test]
fn zz_wp362_decltype_found_set_differs() {
    pairs::differ(&dir("decltype-found-set")).unwrap();
}

/// A found set whose elements and owner the rename moves is equal under the rule.
#[test]
fn zz_wp362_found_set_renamed_is_equal() {
    pairs::equal(&dir("rename-found-set")).unwrap();
}

/// A found set mixing moved and unmoved declarations is equal under the rule.
#[test]
fn zz_wp362_found_set_partly_renamed_is_equal() {
    pairs::equal(&dir("rename-found-set-split")).unwrap();
}

/// An explicit `this->fn` with a found set and no owner (the set is its only
/// `expr_maps` row) differs when the set does: clang 8 against 9.
#[test]
fn zz_wp362_this_arrow_found_set_differs() {
    pairs::differ(&dir("this-arrow-found-set")).unwrap();
}

/// The same found set in another declaration order: the pair is equal (the
/// set is written sorted; unsorted, `Mid::N::v` differs).
#[test]
fn zz_wp362_found_set_order_is_not_written() {
    pairs::equal(&dir("using-order")).unwrap();
}
