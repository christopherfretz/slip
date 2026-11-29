#!/bin/bash
# usage: noclang.sh <label> <mutant|none> <require_all 0|1>
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null
export SLIP_TEST_ROOT=/build/slip-helper/rev178c-test
unset SLIP_CLANG
L=/Volumes/AgentWork/slip-helper/.build/review-178/c/mut
f=
if [ "$2" != none ]; then out=$(python3 -I $L/apply.py $2) || { echo "$1 APPLY-FAILED" >> $L/summary.txt; exit; }; f=$(echo "$out" | awk '{print $3}'); fi
if [ "$3" = 1 ]; then export SLIP_REQUIRE_ALL=1; else unset SLIP_REQUIRE_ALL; fi
PATH=/Volumes/AgentWork/slip-helper/.toolchain/cargo/bin:/root/.local/bin:/usr/local/bin:/build/slip-helper/rev178c-nopath timeout 1200 cargo test -p xtask --test transform s6_4_clang_lint -- --nocapture > $L/$1.log 2>&1
rc=$?
[ -n "$f" ] && git checkout -- "$f"
echo "$1 ($2, REQUIRE_ALL=$3) rc=$rc $(grep -E '^test result' $L/$1.log | head -1) | $(grep -E 'SKIP s6_4|panicked' $L/$1.log | head -2 | tr '\n' ' ')" >> $L/summary.txt
