#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175h
H=/Volumes/AgentWork/slip-helper/.build/review-175/h
R=$H/regr.txt
run() { n=$1; shift; cargo test "$@" > $H/regr_$n.log 2>&1; echo "$n rc=$? $(grep -E '^test result' $H/regr_$n.log | tr '\n' ' ')" >> $R; }
run fold -p slip_reduce --test fold
run relocate_fold -p slip_refactor --test relocate_fold
run relocate_render -p slip_refactor --test relocate_render
run migrate -p slip_model --test migrate
run pitfalls -p slip_cli --test pitfalls
run digest -p slip_digest --lib
echo ALLDONE >> $R
