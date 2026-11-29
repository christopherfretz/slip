#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174d/testroot ZZ174D_OUT=/build/slip-helper/zz-174d/out ZZ174D_CASES=${1:-3000}
L=/Volumes/AgentWork/slip-helper/.build/review-174/d/logs
timeout 1800 cargo test -p slip_apply --test zz_review174d_apply zzd_root -- --nocapture > $L/diff.log 2>&1; echo "DIFF exit=$?" >> $L/diff.log
python3 -I /Volumes/AgentWork/slip-helper/.build/review-174/d/tokcmp.py /build/slip-helper/zz-174d/out > $L/tokcmp.log 2>&1; echo "TOK exit=$?" >> $L/tokcmp.log
