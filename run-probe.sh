#!/bin/bash
# usage: run-probe.sh TESTNAME... ; runs the zz_ probe test binaries
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174g/testroot ZZ174F_OUT=/build/slip-helper/zz-174g/probe ZZ174E_OUT=/build/slip-helper/zz-174g/probe-e ZZ174G_OUT=/build/slip-helper/zz-174g/probe-g
mkdir -p $ZZ174F_OUT $ZZ174E_OUT $ZZ174G_OUT $SLIP_TEST_ROOT
L=/Volumes/AgentWork/slip-helper/.build/review-174/g/logs
tag=$1; shift
args=()
for t in "$@"; do args+=(--test "$t"); done
timeout 1200 cargo test -p slip_apply "${args[@]}" -- --nocapture --test-threads 1 > $L/probe-$tag.log 2>&1; echo "PROBE exit=$?" >> $L/probe-$tag.log
