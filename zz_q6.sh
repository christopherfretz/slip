#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172s2 || exit 9
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-172s2fu/troot
mkdir -p $SLIP_TEST_ROOT
L=/Volumes/AgentWork/slip-helper/.build/review-172/s2fu/q6
run() { n=$1; shift; echo "=== $n start $(date +%T)"; cargo test "$@" > $L/$n.log 2>&1; echo "=== $n exit $? $(date +%T)"; grep -E "^test result|FAILED|panicked" $L/$n.log | head -8; }
run reduce_lib -p slip_reduce --lib
run reduce_existing -p slip_reduce --test existing
run digest_lib -p slip_digest --lib
run digest_rules -p slip_digest --test rules
run cli_enumerate -p slip_cli --test enumerate
run cli_lib -p slip_cli --lib
run cli_declare -p slip_cli --test declare
echo ALLDONE
