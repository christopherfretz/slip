//! WP-1057: `relocated()` with an input that no found place names. Only the check of the
//! inputs can say that it moved.
use slip_cli::negatives::{Leads, relocated};
use slip_model::{Digest, FileRef, Found};

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

#[test]
fn wp1057_an_input_without_a_place_that_moved_is_told() {
    let scratch = case_scratch::Scratch::in_test_root_or_temp("wp1057-inputs-asked").unwrap();
    let dir = std::fs::canonicalize(&scratch).unwrap();
    let (a, b) = (dir.join("a.h"), dir.join("b.h"));
    std::fs::write(&b, "x").unwrap();
    std::os::unix::fs::symlink(&b, &a).unwrap();
    let path = a.into_os_string().into_encoded_bytes();
    let input = FileRef { path, size: 1, content: Digest([0; 32]) };
    let said = relocated(&mut Leads::default(), &Found::default(), &[input]);
    assert!(said.is_some_and(|why| why.contains("now leads to")));
}
