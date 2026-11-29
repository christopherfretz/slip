#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-189 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-189
L=/Volumes/AgentWork/slip-helper/.build/review-189/q7.log
: > $L
for c in "slip_digest --lib" "slip_verify --test relaxed" "slip_model --test formats" "slip_model --test editset" "slip_cli --test verify_job"; do
  echo "== $c" >> $L
  timeout 1800 cargo test -p $c >> $L 2>&1
  echo "RC $c = $?" >> $L
done
echo Q7DONE >> $L
