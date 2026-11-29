#!/bin/bash
# usage: run.sh K1 K2 ...  (re-check d mutation runner; reverts the mutated file after each)
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-122c
D=/Volumes/AgentWork/slip-helper/.build/review-122/d
cd $W || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-122d
mkdir -p $SLIP_TEST_ROOT
OUT=$D/mut
for k in "$@"; do
  case $k in Y*) py=$OUT/mine.py;; *) py=/Volumes/AgentWork/slip-helper/.build/impl-122-fr3/mut/mutants.py;; esac
  f=$(python3 -I $py "$k" 2>$OUT/$k.apply.err) || { echo "$k APPLYFAIL $(tail -1 $OUT/$k.apply.err)" >> $OUT/results.txt; continue; }
  cargo test -p slip_digest --lib -- reach:: > $OUT/$k.lib.log 2>&1; a=$?
  cargo test -p slip_digest --test reach > $OUT/$k.reach.log 2>&1; b=$?
  p=-
  case $k in MF2-*|MF3-*|O7-*|O1-*|P2-*|Y*)
    ZZ_DIR=$D/probes/c ZZ_MODES=t1,r0,r1 cargo test -p slip_digest --lib zz_probe -- --nocapture > $OUT/$k.probe.log 2>&1
    ZZ_DIR=$D/probes/q1 cargo test -p slip_digest --lib zz_probe -- --nocapture >> $OUT/$k.probe.log 2>&1
    ZZ_DIR=$D/probes/q2 cargo test -p slip_digest --lib zz_probe -- --nocapture >> $OUT/$k.probe.log 2>&1
    p=$(python3 -I $D/judge.py $OUT/$k.probe.log | grep -vc "WRONG=none");;
  esac
  git checkout -- $f
  fl=$(grep -h "^    [a-z_:0-9]*$" $OUT/$k.lib.log $OUT/$k.reach.log | sort -u | tr -d ' ' | tr '\n' ' ')
  echo "$k lib=$a reach=$b probes_notnone=$p failed: $fl" >> $OUT/results.txt
done
echo DONE >> $OUT/results.txt
