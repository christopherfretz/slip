#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-172c
L=/Volumes/AgentWork/slip-helper/.build/review-172/c/logs
run() { n=$1; shift; cargo test "$@" > $L/q5-$n.log 2>&1; echo "$n exit=$? $(grep -E '^test result' $L/q5-$n.log | tr '\n' ' ')" >> $L/q5-summary.txt; }
run lib -p slip_digest --lib
run rules -p slip_digest --test rules
run owned -p slip_digest --test owned_lists
run differ -p slip_digest --test differ
run equal -p slip_digest --test equal
run cli -p slip_cli --test owned_lists
run verify -p slip_verify
echo DONE >> $L/q5-summary.txt
