#!/bin/bash
# usage: runmut.sh LOG MUTANT|base|rev:<commit> PROBE-PREFIX
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b
D=/Volumes/AgentWork/slip-helper/.build/review-126/d
cd $W || exit 1
case "$2" in
  base) ;;
  rev:*) git -C $W checkout ${2#rev:} -- crates/slip_digest/src ;;
  *) python3 -I $D/mut/mutants.py $2 || exit 1 ;;
esac
$D/tools/run.sh $1 equal $3
git -C $W checkout 972f22ca -- crates/slip_digest/src
git -C $W status --short
