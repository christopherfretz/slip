#!/bin/bash
# The looser rule (mut12.py "L looser rule"): the g probe and the insertions tests under it.
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174g/testroot ZZ174G_OUT=/build/slip-helper/zz-174g/probe-L
mkdir -p $ZZ174G_OUT $SLIP_TEST_ROOT
B=/Volumes/AgentWork/slip-helper/.build/review-174/g
python3 -I $B/mut12.py "L looser rule" || exit 1
timeout 1200 cargo test -p slip_apply --test zz_review174g_apply --test insertions --no-fail-fast -- --nocapture --test-threads 1 > $B/logs/L.log 2>&1; echo "L exit=$?" >> $B/logs/L.log
git checkout -- crates/slip_apply/src
echo LDONE >> $B/logs/L.log
