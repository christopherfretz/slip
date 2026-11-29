#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211
D=/Volumes/AgentWork/slip-helper/.build/review-211
cd $W || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-211
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
$D/tools/run.sh head5 equal
cargo test -p slip_digest --lib > $D/logs/reg-lib.log 2>&1; echo "### status $?" >> $D/logs/reg-lib.log
cargo test -p slip_digest --test operands > $D/logs/reg-operands.log 2>&1; echo "### status $?" >> $D/logs/reg-operands.log
cargo test -p slip_cli --test pitfalls > $D/logs/reg-pitfalls.log 2>&1; echo "### status $?" >> $D/logs/reg-pitfalls.log
echo REG-DONE > $D/logs/reg.done
