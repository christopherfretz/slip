#!/bin/bash
# usage: run.sh <log> <cargo args...>
log=/Volumes/AgentWork/slip-helper/.build/review-191/b/$1; shift
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-191b
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-191b
mkdir -p "$SLIP_TEST_ROOT"
cargo "$@" > "$log" 2>&1
echo "EXIT=$?" >> "$log"
