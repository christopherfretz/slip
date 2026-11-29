#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
OUT=/Volumes/AgentWork/slip-helper/.build/review-122/c/mut
for k in "$@"; do
  if [ "$k" != base ]; then python3 -I $OUT/mutants.py "$k" >/dev/null || { echo "$k APPLYFAIL" >> $OUT/results2.txt; continue; }; fi
  ZZ_DIR=/Volumes/AgentWork/slip-helper/.build/review-122/c/probes ZZ_MODES=t1,r0,r1 cargo test -p slip_digest --lib zz_probe -- --nocapture > $OUT/probe-$k.log 2>&1; a=$?
  git checkout -- crates/slip_digest/src/reach.rs
  echo "$k probe=$a" >> $OUT/results2.txt
done
echo DONE >> $OUT/results2.txt
