#!/bin/bash
# usage: probe.sh <test-file> <log> [extra args]
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175h
export SLIP_REQUIRE_ALL=1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
t=$1; log=$2; shift 2
cargo test -p slip_refactor --test "$t" -- --nocapture --test-threads 4 "$@" > "$log" 2>&1
echo "EXIT $?" >> "$log"
echo ALLDONE >> "$log"
