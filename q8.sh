#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208 && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-208
L=/Volumes/AgentWork/slip-helper/.build/review-208/q8.log; : > $L
run() { local s=$(date +%s); cargo test -q "$@" > /tmp/zz208-q8-last.txt 2>&1; local rc=$?; echo "== $* rc=$rc $(( $(date +%s)-s ))s $(grep -E 'test result' /tmp/zz208-q8-last.txt | tail -1)" >> $L; grep -E "FAILED|panicked" /tmp/zz208-q8-last.txt | head -5 >> $L; }
run -p slip_digest --lib
for t in determinism rules differ equal api_keys; do run -p slip_digest --test $t; done
run -p slip_cli --test ownership_fold
run -p slip_cli --test pitfalls
echo EXIT >> $L
