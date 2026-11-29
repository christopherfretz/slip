#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122b || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
L=/Volumes/AgentWork/slip-helper/.build/review-122/b/mut
for m in "$@"; do
  f=$(python3 -I $L/mutants.py "$m") || { echo "$m APPLYFAIL" >> $L/summary.txt; continue; }
  cargo test -p slip_digest --lib --test reach > $L/$m.log 2>&1
  rc=$?
  fails=$(grep -E "^    [a-z_:0-9]+$" $L/$m.log | tr '\n' ' ')
  echo "$m rc=$rc $(grep -c 'test result: ok' $L/$m.log)ok $(grep -cE '^error(\[|:)' $L/$m.log)err killed=$(grep -c 'killed' $L/$m.log) fails: $fails" >> $L/summary.txt
  git checkout -- "$f"
done
echo DONE >> $L/summary.txt
