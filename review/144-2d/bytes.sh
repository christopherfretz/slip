#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-144d || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
L=/Volumes/AgentWork/slip-helper/.build/review-144/2d
for c in 4b0eafd7 3f2a2a8f 0d11f3a1 0d11f3a1~1; do
  git checkout -q --detach $c || { echo "CHECKOUT FAIL $c"; continue; }
  cp $L/zz_bytes.rs crates/slip_digest/tests/zz_bytes.rs
  n=$(echo $c | tr '~' '_')
  cargo test -p slip_digest --test zz_bytes -- --nocapture > $L/bytes-$n.log 2>&1
  echo "$c EXIT $?"
done
git checkout -q --detach 4b0eafd7
git log --oneline -1
echo BYTES-DONE
