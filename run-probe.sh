#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-174f/testroot ZZ174F_OUT=/build/slip-helper/zz-174f/probe ZZ174E_OUT=/build/slip-helper/zz-174f/probe-e
mkdir -p $ZZ174F_OUT $ZZ174E_OUT
L=/Volumes/AgentWork/slip-helper/.build/review-174/f/logs
timeout 900 cargo test -p slip_apply --test zz_review174f_apply --test zz_review174e_apply -- --nocapture --test-threads 1 > $L/probe.log 2>&1; echo "PROBE exit=$?" >> $L/probe.log
