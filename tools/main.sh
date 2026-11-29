#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211
D=/Volumes/AgentWork/slip-helper/.build/review-211
cd $W || exit 1
git checkout d3740ce0 -- crates/slip_digest/src
git diff --stat 38ff6ab1 -- crates/slip_digest/src > $D/logs/main-src.diffstat
$D/tools/run.sh main-probes equal
$D/tools/dump.sh main
git checkout 38ff6ab1 -- crates/slip_digest/src
git status --short > $D/logs/main-restore.status
echo MAIN-DONE >> $D/logs/main-restore.status
