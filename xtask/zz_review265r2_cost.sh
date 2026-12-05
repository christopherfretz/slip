#!/bin/bash
# review-265r2: back-to-back CPU (user+sys incl. children) and wall per test binary, head then main.
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r2
W=/Volumes/AgentWork/slip-helper/slip/.worktrees
TIMEFORMAT='%U %S %R'
meas() { local label=$1 dir=$2; shift 2; local t
  t=$( { time ( cd $dir && cargo test -q "$@" > /dev/null 2>&1 ) ; } 2>&1 ); local rc=$?
  python3 -c "u,s,r=map(float,'$t'.split()); print(f'$label | {u+s:.2f} CPU-s | {r:.2f} wall | rc=$rc')"; }
for i in 1 2; do
for spec in "xtask --test lint" "xtask --test metered_boundary" "slip_refactor --test relocate_blocks" "slip_kiln --lib" "slip_digest --lib" "slip_digest --test rules" "slip_exec --test pool"; do
  set -- $spec
  meas "head $spec" $W/review-265r2 -p "$@"
  if [ "$spec" != "xtask --test metered_boundary" ]; then meas "main $spec" $W/review-265r2-main -p "$@"; fi
done
done
