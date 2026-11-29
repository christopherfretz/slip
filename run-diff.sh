#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174g/testroot ZZ174D_OUT=/build/slip-helper/zz-174g/out ZZ174D_CASES=3000
mkdir -p $SLIP_TEST_ROOT $ZZ174D_OUT
L=/Volumes/AgentWork/slip-helper/.build/review-174/g/logs
F=/Volumes/AgentWork/slip-helper/.build/review-174
cp $F/f/zz_fr5_diff.rs crates/slip_apply/tests/zz_fr5_diff.rs
timeout 2400 cargo test -p slip_apply --test zz_fr5_diff -- --nocapture --test-threads 1 > $L/diff.log 2>&1; echo "DIFF exit=$?" >> $L/diff.log
python3 -I $F/d/tokcmp.py /build/slip-helper/zz-174g/out > $L/tokcmp.log 2>&1; echo "TOK exit=$?" >> $L/tokcmp.log
python3 -I $F/d/tokdiff.py $L/tokcmp.log > $L/tokdiff.log 2>&1; echo "TOKDIFF exit=$?" >> $L/tokdiff.log
python3 -I $F/f/tokcmp5.py /build/slip-helper/zz-174g/out > $L/tokcmp5.log 2>&1; echo "TOK5 exit=$?" >> $L/tokcmp5.log
echo ALLDIFFDONE >> $L/tokcmp5.log
