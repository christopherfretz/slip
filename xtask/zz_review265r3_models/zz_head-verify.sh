#!/bin/bash
# review-265r3: head verification runs, sequential.
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-265r3 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r3
L=/Volumes/AgentWork/slip-helper/.build/review-265/r3/logs
cargo xtask lint > $L/head-xtask-lint.log 2>&1; echo "xtask lint rc=$?" >> $L/head-summary.txt
for spec in "xtask --test lint" "xtask --test metered_boundary" "xtask --test ci" "slip_kiln --lib" "slip_refactor --test relocate_blocks" "slip_exec --test pool" "slip_digest --test rules wp180_fr3" "slip_digest --lib"; do
  set -- $spec
  name=$(echo "$spec" | tr ' -' '__')
  if [ "$1" = slip_digest ] && [ "$3" = rules ]; then
    cargo test -p slip_digest --test rules wp180_fr3 -- --nocapture > $L/head-$name.log 2>&1
  else
    cargo test -p "$@" > $L/head-$name.log 2>&1
  fi
  echo "$spec rc=$? $(grep -E '^test result' $L/head-$name.log | tail -1)" >> $L/head-summary.txt
done
cargo clippy --workspace --all-targets -- -D warnings > $L/head-clippy.log 2>&1; echo "clippy rc=$?" >> $L/head-summary.txt
echo DONE >> $L/head-summary.txt
