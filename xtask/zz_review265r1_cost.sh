#!/bin/bash
# Re-check 1 of WP-265 (probe): test-binary CPU, head vs base, builds excluded.
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-265r1 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r1
export TIMEFORMAT='real=%R user=%U sys=%S'
L=/Volumes/AgentWork/slip-helper/.build/review-265/r1/logs
t() { local name=$1; shift; { time "$@" > $L/$name.log 2>&1 ; } 2>> $L/$name.log; echo "$name: $(grep -E '^test result' $L/$name.log | tr '\n' ' ') $(grep real= $L/$name.log)"; }
FILES=$(git diff --name-only 565e26c09 caa4312b7 -- crates xtask)
for side in base head; do
  if [ $side = base ]; then git checkout -q 565e26c09 -- $FILES; else git checkout -q caa4312b7 -- $FILES; fi
  cargo test -p slip_refactor --test relocate_blocks --no-run > $L/build-$side.log 2>&1
  cargo test -p xtask --test lint --no-run >> $L/build-$side.log 2>&1
  cargo test -p slip_exec --test pool --no-run >> $L/build-$side.log 2>&1
  for rep in 1 2; do
    t c2-$side-relocate-$rep cargo test -p slip_refactor --test relocate_blocks
    t c2-$side-lint-$rep cargo test -p xtask --test lint
    t c2-$side-pool-$rep cargo test -p slip_exec --test pool
  done
  t c2-$side-noop cargo test -p xtask --test lint nothing_matches_zz
done
git status --short
echo DONE
