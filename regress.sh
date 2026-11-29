#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186c
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-186c
L=/Volumes/AgentWork/slip-helper/.build/review-186/c
run() { n=$1; shift; cargo test "$@" > $L/reg_$n.log 2>&1; echo "$n exit=$? $(grep -E '^test result' $L/reg_$n.log | tr '\n' ' ')" >> $L/regress.log; }
: > $L/regress.log
run digest_lib -p slip_digest --lib
run digest_claims -p slip_digest --test claims
run digest_fold -p slip_digest --test fold_differential -- --nocapture
run model_claims -p slip_model --test claims
run model_declared -p slip_model --test declared
run model_formats -p slip_model --test formats
run verify_claims -p slip_verify --test claims
echo REGRESS-DONE >> $L/regress.log
