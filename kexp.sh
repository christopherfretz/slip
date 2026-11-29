#!/bin/bash
# Q1(d): the gate on head 4c5ebad5a with Kiln at 41741ec90 (K-F3), in the temporary worktree zz-122e-fr3.
E=/Volumes/AgentWork/slip-helper/.build/review-122/e
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/zz-122e-fr3 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-122e
git -C kiln log --oneline -1 > $E/logs/kexp.log
cargo test -p slip_digest --test reach -- reach_gate_all_pairs >> $E/logs/kexp.log 2>&1
echo "EXIT $?" >> $E/logs/kexp.log
