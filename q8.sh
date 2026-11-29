#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180d
mkdir -p $SLIP_TEST_ROOT
L=/Volumes/AgentWork/slip-helper/.build/review-180/d/logs
run() { n=$1; shift; echo "== $n" ; cargo test "$@" > $L/q8-$n.log 2>&1; echo "RC $n $?"; }
run digest-rules -p slip_digest --test rules
run digest-lib -p slip_digest --lib
run digest-inert -p slip_digest --test inert
run kiln-lib -p slip_kiln --lib
run kiln-snippet -p slip_kiln --test snippet
run cli-rebuilt -p slip_cli --test rebuilt
run cli-obs -p slip_cli --test ownership_observers
run cli-pitfalls -p slip_cli --test pitfalls
echo Q8_DONE
