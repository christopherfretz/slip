#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180d
L=/Volumes/AgentWork/slip-helper/.build/review-180/d/logs
for n in 1000 4000 12000; do
  ZZ_N=$n cargo test -p slip_digest --test zz_review180d -- --nocapture --exact zz_cost > $L/cost$n.log 2>&1; echo "RC cost$n $?"
done
cargo test -p slip_digest --test zz_review180d -- --nocapture --exact zz_d_cost_names > $L/costnames.log 2>&1; echo "RC names $?"
cargo test -p slip_digest --test rules -- --nocapture --exact wp180_fr3_from_record_is_not_quadratic_g2_g3 > $L/costfr3.log 2>&1; echo "RC fr3 $?"
echo COST_DONE
