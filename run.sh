#!/bin/bash
# usage: run.sh LOGNAME cmd...
name=$1; shift
log=/Volumes/AgentWork/slip-helper/.build/review-122/e/logs/$name.log
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122e || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-122e
mkdir -p $SLIP_TEST_ROOT
"$@" > $log 2>&1
echo "EXIT $?" >> $log
