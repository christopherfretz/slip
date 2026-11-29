#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180e
L=/Volumes/AgentWork/slip-helper/.build/review-180/e/logs/reg.log
: > $L
cargo test --no-fail-fast -p slip_digest --test rules --test inert --test owned_lists --lib >> $L 2>&1; echo "=== EXIT digest $?" >> $L
cargo test --no-fail-fast -p slip_verify --lib >> $L 2>&1; echo "=== EXIT verify $?" >> $L
echo "=== DONE" >> $L
