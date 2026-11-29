#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-209 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-209
L=/Volumes/AgentWork/slip-helper/.build/review-209/logs
: > $L/q7-summary.txt
run() { n=$1; shift; cargo test "$@" > $L/q7-$n.log 2>&1; echo "$n exit=$? $(grep -E '^test result' $L/q7-$n.log | tr '\n' ' ')" >> $L/q7-summary.txt; }
run lib -p slip_digest --lib
run rules -p slip_digest --test rules
run equal -p slip_digest --test equal
run differ -p slip_digest --test differ
run owned -p slip_digest --test owned_lists
run cli -p slip_cli --test declare
echo DONE >> $L/q7-summary.txt
