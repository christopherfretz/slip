#!/bin/bash
for n in 1000 2000 4000; do
  /Volumes/AgentWork/slip-helper/.build/review-180/c/run.sh cost$n ZZ_N=$n -- test -p slip_digest --test zz_review180 -- --nocapture zz_cost
done
echo ALLDONE > /Volumes/AgentWork/slip-helper/.build/review-180/c/logs/cost.done
