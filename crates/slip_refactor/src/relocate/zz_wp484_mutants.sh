#!/usr/bin/env bash
# Review probe (WP-484 r2). Run from the repo root on probes/review-322r2.
# Applies one mutant at a time (crates/slip_refactor/src/relocate/zz_wp484_mutate.py),
# runs the PR's wp484 tests and the review probes (zz484), and reverts.
#   MC  template-parameter projection dropped in HolderCache::parameter_carrier
#   MD  holder::closure_owner returns the raw closure owner (no text_owner, no projection)
#   ME  holder::closure_text_ctx returns the raw closure owner
#   MG1 a raw `.enclosing` read in requalify/rows.rs after its `#[cfg(test)] fn p0`
#   MG2 a destructured raw `enclosing` read in requalify/s2_linkage.rs
# At b603c0955: MC/MD/ME pass every slip_refactor lib and slip_cli verify test and fail
# zz484_accessor_unreached_branches; MG1 passes every test (the structural guard
# included); MG2 is caught only by the s2 behaviour tests, not by the guard.
set -u
for m in MC MD ME MG1 MG2; do
  python3 -I crates/slip_refactor/src/relocate/zz_wp484_mutate.py . "$m" || continue
  cargo test -p slip_refactor --lib -- wp484 zz484 2>&1 | grep -E '^test .*(FAILED|ok)$|test result'
  cargo test -p slip_cli --test verify -- wp484 2>&1 | grep -E 'test result'
  git checkout -q -- crates/slip_refactor/src
done
