#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d
E=/Volumes/AgentWork/slip-helper/.build/review-174/e
D=/Volumes/AgentWork/slip-helper/.build/review-174/d
cd $W && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
OUT=/build/slip-helper/zz-174e/out
mkdir -p $OUT
export SLIP_TEST_ROOT=/build/slip-helper/zz-174e/testroot ZZ174D_OUT=$OUT ZZ174D_CASES=${1:-3000}
timeout 1800 cargo test -p slip_apply --test zz_review174d_apply -- --nocapture --test-threads 1 > $E/logs/diff.log 2>&1; echo "DIFF exit=$?" >> $E/logs/diff.log
python3 -I $D/tokcmp.py $OUT > $E/logs/tokcmp.log 2>&1; echo "TOK exit=$?" >> $E/logs/tokcmp.log
python3 -I $D/tokdiff.py $E/logs/tokcmp.log > $E/logs/tokdiff.log 2>&1; echo "TOKDIFF exit=$?" >> $E/logs/tokdiff.log
echo ALLDONE >> $E/logs/tokdiff.log
