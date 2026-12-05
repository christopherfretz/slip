#!/bin/bash
# review-265r3: back-to-back CPU (user+sys incl. children) and wall per test binary, head vs main.
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r3
W=/Volumes/AgentWork/slip-helper/slip/.worktrees
OUT=/Volumes/AgentWork/slip-helper/.build/review-265/r3/logs/cost.txt
TIMEFORMAT='%U %S %R'
B="-p xtask -p slip_digest -p slip_kiln -p slip_refactor -p slip_exec"
(cd $W/review-265r3 && cargo test $B --no-run -q > /dev/null 2>&1); echo "head built rc=$?" >> $OUT
(cd $W/review-265r3-main && cargo test $B --no-run -q > /dev/null 2>&1); echo "main built rc=$?" >> $OUT
meas() { local label=$1 dir=$2; shift 2; local t
  t=$( { time ( cd $dir && cargo test -q "$@" > /dev/null 2>&1 ) ; } 2>&1 ); local rc=$?
  python3 -I -c "u,s,r=map(float,'$t'.split()); print(f'$label | {u+s:.3f} CPU-s | {r:.2f} wall | rc=$rc')" >> $OUT; }
for i in 1 2 3 4 5 6 7 8 9 10; do
  meas "head xtask --test lint" $W/review-265r3 -p xtask --test lint
  meas "main xtask --test lint" $W/review-265r3-main -p xtask --test lint
done
for i in 1 2 3; do
  meas "head xtask --test metered_boundary" $W/review-265r3 -p xtask --test metered_boundary
  for spec in "slip_kiln --lib" "slip_exec --test pool" "slip_refactor --test relocate_blocks"; do
    set -- $spec
    meas "head $spec" $W/review-265r3 -p "$@"
    meas "main $spec" $W/review-265r3-main -p "$@"
  done
done
for i in 1 2; do
  for spec in "slip_digest --test rules" "slip_digest --lib"; do
    set -- $spec
    meas "head $spec" $W/review-265r3 -p "$@"
    meas "main $spec" $W/review-265r3-main -p "$@"
  done
done
echo DONE >> $OUT
