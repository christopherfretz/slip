#!/bin/bash
# usage: run.sh <logname> <VAR=val...> -- <cargo args>
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180c
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
log=/Volumes/AgentWork/slip-helper/.build/review-180/c/logs/$1.log; shift
while [ "$1" != "--" ]; do export "$1"; shift; done; shift
cargo "$@" > $log 2>&1
echo "EXIT $?" >> $log
