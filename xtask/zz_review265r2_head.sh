#!/bin/bash
# review-265r2: lint, clippy and the touched binaries on head (env.sh sourced).
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r2
step() { echo "== $*"; "$@" 2>&1 | grep -E "^test result|FAILED|panicked|^error|^warning: unused|violation|^zz " | head -20; echo "rc=${PIPESTATUS[0]}"; }
step cargo xtask lint
step cargo test -p xtask --test lint
step cargo test -p xtask --test metered_boundary
step cargo test -p xtask --test zz_review265r2_lint -- --nocapture
step cargo test -p slip_kiln --lib
step cargo test -p slip_digest --test rules
step cargo test -p slip_refactor --test relocate_blocks
step cargo test -p slip_exec --test pool
step cargo clippy -p slip_digest -p slip_kiln -p xtask -p slip_exec -p slip_refactor --all-targets --message-format short -- -D warnings
