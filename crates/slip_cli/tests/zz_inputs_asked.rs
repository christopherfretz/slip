//! `relocated()` with an input that no found place names: only the check of the inputs can
//! say that it moved.
use slip_cli::negatives::{Leads, relocated};
use slip_model::{Digest, FileRef, Found};

#[test]
fn zz_an_input_without_a_place_that_moved_is_told() {
    let dir = std::env::temp_dir().join(format!("zz-inputs-asked-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(dir).unwrap();
    let (a, b) = (dir.join("a.h"), dir.join("b.h"));
    std::fs::write(&b, "x").unwrap();
    let _ = std::fs::remove_file(&a);
    std::os::unix::fs::symlink(&b, &a).unwrap();
    let path = a.clone().into_os_string().into_encoded_bytes();
    let input = FileRef { path, size: 1, content: Digest([0; 32]) };
    let said = relocated(&mut Leads::default(), &Found::default(), &[input]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(said.is_some_and(|why| why.contains("now leads to")));
}
