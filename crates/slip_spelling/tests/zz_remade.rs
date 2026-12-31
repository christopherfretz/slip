//! A directory removed and made again at one path, then reached by another
//! spelling: the new directory's names decide, not the old listing.

use std::path::PathBuf;

#[test]
fn zz_remade_directory_is_listed_again() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("folding/zz-remade");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("d")).unwrap();
    let base = std::fs::canonicalize(&base).unwrap();
    std::fs::write(base.join("d/g.g"), "").unwrap();
    if !base.join("D/g.g").exists() {
        eprintln!("zz_remade: skipped: no volume that folds here");
        return;
    }
    std::fs::write(base.join("d/h.h"), "").unwrap();
    assert_eq!(slip_spelling::real_path(&base.join("d/g.g")).unwrap(), base.join("d/g.g"));
    // Renamed away, so its inode stays taken and the new `d` gets another.
    std::fs::rename(base.join("d"), base.join("gone")).unwrap();
    std::fs::create_dir(base.join("d")).unwrap();
    std::fs::write(base.join("d/H.h"), "").unwrap();
    assert_eq!(slip_spelling::real_path(&base.join("D/h.h")).unwrap(), base.join("d/H.h"));
}
