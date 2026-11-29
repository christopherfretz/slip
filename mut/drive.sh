#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180d
L=/Volumes/AgentWork/slip-helper/.build/review-180/d/mut/rt
mkdir -p $L
for m in "$@"; do
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --test rules --test owned_lists --test zz_review180d -- --skip cost > $L/$m.digest.log 2>&1; echo "EXIT $?" >> $L/$m.digest.log
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --lib late_tests > $L/$m.late.log 2>&1; echo "EXIT $?" >> $L/$m.late.log
  case $m in base|D_*|M_*note) ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --test inert > $L/$m.inert.log 2>&1; echo "EXIT $?" >> $L/$m.inert.log;; esac
  extra=""; case $m in base|M_pp) extra="--test ownership_fold --test stages --test args";; esac
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers --test owned_lists $extra > $L/$m.cli.log 2>&1; echo "EXIT $?" >> $L/$m.cli.log
  echo "$m done" >> $L/progress
done
echo ALLDONE >> $L/progress
