#!/bin/bash
# usage: runp.sh <logname> <cargo test args...>
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-186d
L=/Volumes/AgentWork/slip-helper/.build/review-186/d
n=$1; shift
cargo test "$@" > $L/$n.log 2>&1
echo "DONE exit=$?" >> $L/$n.log
