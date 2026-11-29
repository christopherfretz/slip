#!/bin/bash
# usage: run.sh K1 K2 ...
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
OUT=/Volumes/AgentWork/slip-helper/.build/review-122/c/mut
for k in "$@"; do
  python3 -I $OUT/mutants.py "$k" >/dev/null || { echo "$k APPLYFAIL" >> $OUT/results.txt; continue; }
  cargo test -p slip_digest --lib -- reach:: > $OUT/$k.lib.log 2>&1; a=$?
  cargo test -p slip_digest --test reach > $OUT/$k.reach.log 2>&1; b=$?
  git checkout -- crates/slip_digest/src/reach.rs
  fl=$(grep -h "^    [a-z_:0-9]*$" $OUT/$k.lib.log $OUT/$k.reach.log | sort -u | tr -d ' ' | tr '\n' ' ')
  echo "$k lib=$a reach=$b failed: $fl" >> $OUT/results.txt
done
echo DONE >> $OUT/results.txt
