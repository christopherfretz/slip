#!/bin/bash
# usage: run-jprobe.sh TAG [mutant]: the g probe's zzg_j_shapes at base or under one mut12 mutant
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174g/testroot ZZ174G_OUT=/build/slip-helper/zz-174g/probe-j-$1
mkdir -p $ZZ174G_OUT $SLIP_TEST_ROOT
B=/Volumes/AgentWork/slip-helper/.build/review-174/g
if [ -n "$2" ]; then python3 -I $B/mut12.py "$2" || exit 1; fi
timeout 900 cargo test -p slip_apply --test zz_review174g_apply -- --nocapture --test-threads 1 zzg_j_shapes > $B/logs/j-$1.log 2>&1; echo "J exit=$?" >> $B/logs/j-$1.log
git checkout -- crates/slip_apply/src
