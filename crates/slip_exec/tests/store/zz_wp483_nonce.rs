//! Review probe (WP-483 r2): spec/exec.md §2 says "A new lock cannot use an
//! old directory by process id alone." A run that ended without its cleanup
//! (crash) leaves its snapshots under tmp/<pid>.d; a later exclusive opener
//! with the same process id must not read them.

use std::fs;

use slip_exec::store::{Access, Store};

use super::{d, scratch};

#[test]
fn zz_wp483_new_lock_with_the_same_pid_does_not_read_old_snapshots() {
    let root = scratch("zz-verify-pre-nonce");
    let first = Store::open(&root, Access::Exclusive).unwrap();
    first.enable_verify_pre().unwrap();
    first.verify_pre().unwrap().publish(&d(7), vec![1, 2, 3]).unwrap();
    assert_eq!(first.verify_pre().unwrap().read(&d(7)).unwrap(), Some(vec![1, 2, 3]));
    // A crash: no cleanup runs, the scratch directory and its entries stay.
    // Only the lock line is gone (as after a stale-lock takeover).
    fs::remove_file(root.join("lock")).unwrap();
    std::mem::forget(first);
    let second = Store::open(&root, Access::Exclusive).unwrap();
    second.enable_verify_pre().unwrap();
    let cache = second.verify_pre().unwrap();
    assert_eq!(cache.read(&d(7)).unwrap(), None, "a new lock read an old run's snapshot");
}
