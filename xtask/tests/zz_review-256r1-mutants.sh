#!/bin/bash
# Applies each mutant, runs the wp256_ tests of test_runner and transform,
# prints the file hash before/after and the failing tests, restores the file.
# Run from the worktree root after `source scripts/env.sh` (cargo function).
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/review-256r1
cd "$W" || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null
for m in "$@"; do
  f=$(python3 -I xtask/tests/zz_review-256r1-mutants.py "$m") || { echo "$m: apply failed"; continue; }
  after=$(sha256sum "$f" | cut -c1-16)
  before=$(git show HEAD:"$f" | sha256sum | cut -c1-16)
  SLIP_TEST_ROOT=/build/slip-helper/zz-review-256r1 cargo test -q --no-fail-fast -p xtask --test test_runner --test transform -- wp256_ > "/Volumes/AgentWork/slip-helper/.build/review-256/r1/logs/mutant-$m.log" 2>&1; rc=$?
  killed=$(grep -E '^    wp256_|^test wp256_.*FAILED' "/Volumes/AgentWork/slip-helper/.build/review-256/r1/logs/mutant-$m.log" | sed 's/^ *//; s/^test //; s/ \.\.\. FAILED//' | sort -u | paste -sd,)
  echo "$m $f $before -> $after exit=$rc killed_by=[$killed]"
  git checkout -q -- "$f"
done
