#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174e/testroot ZZ174E_OUT=/build/slip-helper/zz-174e/probe
mkdir -p $ZZ174E_OUT
timeout 900 cargo test -p slip_apply --test zz_review174e_apply zze_copy_into_context -- --nocapture --test-threads 1 > /Volumes/AgentWork/slip-helper/.build/review-174/e/logs/probe.log 2>&1; echo "PROBE exit=$?" >> /Volumes/AgentWork/slip-helper/.build/review-174/e/logs/probe.log
