#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-126b
D=/Volumes/AgentWork/slip-helper/.build/review-126/d
cd $W || exit 1
python3 -I $D/mut/mutants.py DBG-friend && python3 -I $D/mut/mutants.py DBG2 || { git -C $W checkout 972f22ca -- crates/slip_digest/src; exit 1; }
export SLIP_TEST_THREADS=1
$D/tools/run.sh $1 equal $2
git -C $W checkout 972f22ca -- crates/slip_digest/src
git -C $W status --short
