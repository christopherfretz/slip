#!/bin/bash
D=/Volumes/AgentWork/slip-helper/.build/review-122/d
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-122d
mkdir -p $SLIP_TEST_ROOT
run() { n=$1; shift; "$@" > $D/logs/q6-$n.log 2>&1; echo "$n EXIT $? $(grep -h '^test result' $D/logs/q6-$n.log | tr '\n' ' ')" >> $D/logs/q6.sum; }
: > $D/logs/q6.sum
run lib-reach cargo test -p slip_digest --lib -- reach::
run reach cargo test -p slip_digest --test reach
run written cargo test -p slip_digest --test written_on_off
run differ cargo test -p slip_digest --test differ
run equal cargo test -p slip_digest --test equal
run cli-worker cargo test -p slip_cli --lib -- worker
run pitfalls cargo test -p slip_cli --test pitfalls
echo ALLDONE >> $D/logs/q6.sum
