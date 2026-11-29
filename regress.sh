#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-197
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-197r
O=/Volumes/AgentWork/slip-helper/.build/review-197
run() { n=$1; shift; cargo test "$@" > $O/reg-$n.log 2>&1; echo "$n rc=$? $(grep 'test result' $O/reg-$n.log | tail -1)" >> $O/regress.log; }
: > $O/regress.log
run reduce-lib -p slip_reduce --lib
run reduce-fold -p slip_reduce --test fold
run refactor-relocate_fold -p slip_refactor --test relocate_fold
run refactor-relocate_render -p slip_refactor --test relocate_render
run model-migrate -p slip_model --test migrate
run cli-declare -p slip_cli --test declare
run cli-declared_writer -p slip_cli --test declared_writer
run cli-pitfalls -p slip_cli --test pitfalls
run verify-lib -p slip_verify --lib
echo REGDONE >> $O/regress.log
