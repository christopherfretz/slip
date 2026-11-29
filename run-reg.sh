#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174e/testroot
L=/Volumes/AgentWork/slip-helper/.build/review-174/e/logs
S=$L/reg.status
: > $S
cargo test -p slip_apply -p slip_model --lib --test insertions --no-fail-fast > $L/reg-am.log 2>&1; echo "AM exit=$?" >> $S
cargo test -p slip_reduce --test insertions --no-fail-fast > $L/reg-r.log 2>&1; echo "R exit=$?" >> $S
cargo test -p slip_cli --test insertions --no-fail-fast > $L/reg-cli.log 2>&1; echo "CLI exit=$?" >> $S
echo REGDONE >> $S
