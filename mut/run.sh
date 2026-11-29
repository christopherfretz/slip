#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b
B=/Volumes/AgentWork/slip-helper/.build/review-126/d/mut
cd $W || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-126d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
unset SLIP_DIGEST_ONLY SLIP_DIGEST_DUMP
TESTS=${TESTS:---lib --test differ --test equal --test indeterminate --test operands --test tables --test demand}
for id in "$@"; do
  L=$B/mut-$id.log; : > $L
  if [ "$id" != base ]; then
    python3 -I $B/mutants.py $id >> $L 2>&1 || { echo "$id APPLY-FAILED" >> $B/summary.txt; continue; }
  fi
  timeout 1800 cargo test -p slip_digest --no-fail-fast $TESTS >> $L 2>&1
  echo "### status $? for all" >> $L
  git -C $W checkout -- crates/slip_digest/src
  s=$(grep -E "^test result: FAILED|^    [a-z_:0-9]+$|status [0-9]+ for all" $L | tr '\n' ' ')
  echo "$id: $s" >> $B/summary.txt
done
echo ALLDONE >> $B/summary.txt
