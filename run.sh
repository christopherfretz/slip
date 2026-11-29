#!/bin/bash
# usage: run.sh <logname> <cargo test args...>   (one cargo command; writes DONE line)
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180e
mkdir -p "$SLIP_TEST_ROOT"
L=/Volumes/AgentWork/slip-helper/.build/review-180/e/logs/$1.log
shift
: > "$L"
cargo test "$@" >> "$L" 2>&1
echo "=== DONE EXIT $?" >> "$L"
