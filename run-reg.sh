#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174b && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zzc-174c/testroot
L=/Volumes/AgentWork/slip-helper/.build/review-174/c/logs
cargo test -p slip_model -p slip_apply -p slip_reduce --no-fail-fast > $L/reg-libs.log 2>&1; echo "LIBS exit=$?" >> $L/reg.status
cargo test -p slip_cli --test insertions --test identifier_obligation --test stages --test zz_review174c_cli --no-fail-fast -- --nocapture > $L/reg-cli.log 2>&1; echo "CLI exit=$?" >> $L/reg.status
echo REGDONE >> $L/reg.status
