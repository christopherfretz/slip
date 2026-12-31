#!/bin/sh
# Probe: a run that writes no final.patch. Run at the root of a checkout of the
# reviewed head, with a clean tree; restore it with `git checkout -- crates`.
# Expected of a sound test: the three limit tests FAIL. At the reviewed head
# they pass, because they read the image through vfs.json only.
set -e
sed -i 's/if let Some(patch_path) = &a\.patch$/if let Some(patch_path) = None::<\&std::path::PathBuf>/' \
    crates/slip_cli/src/migrate_run.rs
git diff --stat
cargo test -p slip_cli --test migrate_run -- \
    limit_other_compiler_a_function_behind \
    limit_other_compiler_a_failed_member \
    limit_other_compiler_a_requirement
