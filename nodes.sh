#!/bin/bash
E=/Volumes/AgentWork/slip-helper/.build/review-122/e
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-122e
for t in zz-122e-fr3 rev-122e; do
  cd /Volumes/AgentWork/slip-helper/slip/.worktrees/$t || exit 1
  ZZ_NODES_OUT=$E/logs/nodes-$t.txt cargo test -p slip_digest --test zz_nodes > $E/logs/nodes-$t.log 2>&1
  echo "$t EXIT $?" >> $E/logs/nodes.sum
done
echo ALLDONE >> $E/logs/nodes.sum
