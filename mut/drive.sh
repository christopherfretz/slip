#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180c
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
L=/Volumes/AgentWork/slip-helper/.build/review-180/c/mut/rt
mkdir -p $L
for m in base n1 n7 n8 F_wa1drop F_earlier F_mf2seed F_undef F_compound F_tainted_import c1 c2 c3 c4 c5 c6 c7 c8; do
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --test rules --test zz_review180 -- --skip zz_cost > $L/$m.digest.log 2>&1; echo "EXIT $?" >> $L/$m.digest.log
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers > $L/$m.cli.log 2>&1; echo "EXIT $?" >> $L/$m.cli.log
  echo "$m done" >> $L/progress
done
echo ALLDONE >> $L/progress
