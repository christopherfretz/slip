#!/bin/bash
# usage: run.sh K1 K2 ... : each mutant alone, --lib reach:: then --test reach, reverted after.
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122e
OUT=/Volumes/AgentWork/slip-helper/.build/review-122/e/mut
cd $W || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-122e
mkdir -p $SLIP_TEST_ROOT
for k in "$@"; do
  if grep -q "^ '$k'" $OUT/mine_e.py; then py=$OUT/mine_e.py
  elif grep -q "^ '$k'" /Volumes/AgentWork/slip-helper/.build/impl-122-fr4/mut/fr4.py; then py=/Volumes/AgentWork/slip-helper/.build/impl-122-fr4/mut/fr4.py
  elif grep -q "^ '$k'" /Volumes/AgentWork/slip-helper/.build/review-122/d/mut/mine.py; then py=/Volumes/AgentWork/slip-helper/.build/review-122/d/mut/mine.py
  else py=/Volumes/AgentWork/slip-helper/.build/impl-122-fr3/mut/mutants.py; fi
  if [ -n "$(git status --porcelain --untracked-files=no -- crates/slip_digest/src/reach.rs crates/slip_digest/src/operands.rs crates/slip_digest/src/walk.rs crates/slip_digest/tests/reach.rs)" ]; then echo "$k DIRTY-TREE: stop" >> $OUT/results.txt; exit 1; fi
  f=$(python3 -I $py "$k" 2>$OUT/$k.apply.err) || { echo "$k APPLYFAIL $(tail -1 $OUT/$k.apply.err)" >> $OUT/results.txt; continue; }
  cargo test -p slip_digest --lib -- reach:: > $OUT/$k.lib.log 2>&1; a=$?
  cargo test -p slip_digest --test reach > $OUT/$k.reach.log 2>&1; b=$?
  git checkout -- $f
  fl=$(grep -h "^    [a-z_:0-9]*$" $OUT/$k.lib.log $OUT/$k.reach.log 2>/dev/null | sort -u | tr -d ' ' | tr '\n' ' ')
  echo "$k file=$f lib=$a reach=$b failed: $fl" >> $OUT/results.txt
done
echo "DONE $*" >> $OUT/results.txt
