//! The programs of `verify_job/zz_friend_of_specialisation.rs` in each mode:
//! the value with Clang 19 is 7 before the move and 50 after it, so no mode
//! may publish the image.
use super::one_image_definition::{ENGINE, LADDERS, ORDINARY, STANDARDS, migrate, program};
use super::*;

const PROBE: &str = "inline int n = 7;
template <class U> int probe();
template <> int probe<int>();
template <class T> struct K { friend __attribute__((constructor)) int probe<int>(); };\n";
const STARTED: &str =
    "template <> int probe<int>() { n = 50; return 1; }\nint main() { return n; }\n";

#[test]
fn an_attribute_that_a_friend_adds_to_a_specialisation_is_not_published() {
    let p = program("specialisation", PROBE, STARTED);
    let mut published = vec![];
    for (mode, options, _) in [ENGINE, LADDERS, ORDINARY] {
        for standard in STANDARDS {
            let at = format!("zz-specialisation-{mode}-{standard}");
            let (root, _) = migrate(&p, &at, standard, options);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
            if !patch.is_empty() {
                published.push(format!("{mode} {standard}"));
            }
        }
    }
    assert!(published.is_empty(), "published: {published:?}");
}
