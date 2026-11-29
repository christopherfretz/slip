#!/bin/bash
# usage: mutp.sh LABEL ID[+ID...] DIR... : apply mutants, run probes (probes.sh), revert with git checkout
L=$1; IDS=$2; shift 2
WT=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b
F=$(python3 -I /Volumes/AgentWork/slip-helper/.build/review-106/d/tools/mutapply.py "$IDS") || { echo "apply failed: $F"; exit 1; }
echo "applied $IDS to $F"
bash /Volumes/AgentWork/slip-helper/.build/review-106/d/tools/probes.sh "$L" "$@"
cd $WT && git checkout -- $F && echo "reverted $F"
