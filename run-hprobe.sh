#!/bin/bash
# usage: run-hprobe.sh TAG [script mutant]
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174f/testroot ZZ174F_OUT=/build/slip-helper/zz-174f/probe-h
mkdir -p $ZZ174F_OUT
L=/Volumes/AgentWork/slip-helper/.build/review-174/f/logs
F=/Volumes/AgentWork/slip-helper/.build/review-174/f
tag=$1
if [ -n "$2" ]; then python3 -I $F/$2 "$3" || { echo "APPLYFAIL" > $L/h-$tag.log; exit 1; }; fi
timeout 900 cargo test -p slip_apply --test zz_review174f_apply -- --nocapture --test-threads 1 > $L/h-$tag.log 2>&1; echo "HPROBE exit=$?" >> $L/h-$tag.log
git checkout -- crates/slip_apply/src
