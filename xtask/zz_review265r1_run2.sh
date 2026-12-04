#!/bin/bash
# Re-check 1 of WP-265 (probe): zz probes, Z7/Z8, and head-vs-base test cost.
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-265r1 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r1
export TIMEFORMAT='real=%R user=%U sys=%S'
L=/Volumes/AgentWork/slip-helper/.build/review-265/r1/logs
M="python3 -I /Volumes/AgentWork/slip-helper/.build/review-265/r1/probe/zz_review265r1_mutate.py"
t() { local name=$1; shift; { time "$@" > $L/$name.log 2>&1 ; } 2>> $L/$name.log; echo "$name: $(grep -E '^test result' $L/$name.log | tr '\n' ' ') $(grep real= $L/$name.log)"; }
t zzlint cargo test -p xtask --test zz_review265r1_lint -- --nocapture
grep '^ZZ' $L/zzlint.log
t zzticks cargo test -p slip_refactor --test zz_review265r1_ticks -- --nocapture
grep '^ZZ' $L/zzticks.log
DRV=crates/slip_refactor/tests/common/migrate_driver.rs
sha256sum $DRV
for m in Z7 Z8; do
  $M $m >/dev/null; sha256sum $DRV | cut -c1-64 | sed "s/^/$m mutant /"
  t mut-$m cargo test -p slip_refactor --test relocate_blocks driver_cpu_backstop
  grep -E '^test .*(ok|FAILED)$' $L/mut-$m.log
  git checkout -q $DRV
done
sha256sum $DRV
# Cost at head (binaries already built).
t cost-head-relocate cargo test -p slip_refactor --test relocate_blocks
t cost-head-lint cargo test -p xtask --test lint
t cost-head-pool cargo test -p slip_exec --test pool
# Cost at base 565e26c09 (the main this head holds): its versions of the WP-265 files.
FILES=$(git diff --name-only 565e26c09 caa4312b7 -- crates xtask)
git checkout -q 565e26c09 -- $FILES
t cost-base-relocate cargo test -p slip_refactor --test relocate_blocks
t cost-base-lint cargo test -p xtask --test lint
t cost-base-pool cargo test -p slip_exec --test pool
git checkout -q caa4312b7 -- $FILES
git status --short
echo DONE
