#!/bin/bash
# usage: probe.sh <test-file> <log> [filter]
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175g
export SLIP_REQUIRE_ALL=1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
cargo test -p slip_refactor --test "$1" -- --nocapture ${3:---test-threads 4} > "$2" 2>&1
echo "EXIT $?" >> "$2"
echo ALLDONE >> "$2"
