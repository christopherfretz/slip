#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174b && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zzc-174c/testroot
L=/Volumes/AgentWork/slip-helper/.build/review-174/c/logs
for c in "-p slip_apply --test insertions" "-p slip_apply --test zz_review174c_apply" "-p slip_apply --test zz_review174b_apply" "-p slip_reduce --test insertions" "-p slip_reduce --test zz_review174c_reduce" "-p slip_apply --lib"; do
  log=$L/base-$(echo $c | tr ' ' '_').log
  cargo test $c --no-fail-fast -- --test-threads=4 > $log 2>&1; e=$?
  echo "BASE [$c exit=$e failed=$(grep -E "^    [a-z_0-9:]+$" $log | tr -d ' ' | sort -u | tr '\n' ',')]" >> $L/muts.status
done
