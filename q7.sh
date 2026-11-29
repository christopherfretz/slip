#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-193
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-193
L=/Volumes/AgentWork/slip-helper/.build/review-193/q7.log
: > $L
run() { echo "=== $*" >> $L; cargo test "$@" >> $L 2>&1; echo "=== EXIT $? $*" >> $L; }
run -p slip_refactor --test relocate_blocks
run -p slip_refactor --test relocate_fold
run -p slip_refactor --test relocate_render
run -p slip_reduce --test fold
run -p slip_model --test pins
run -p slip_model --test migrate
run -p slip_reduce --lib
run -p slip_reduce --test pins
run -p slip_cli --test pitfalls
echo Q7-DONE >> $L
