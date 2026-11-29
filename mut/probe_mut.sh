#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c
G=/Volumes/AgentWork/slip-helper/.build/review-175/g
A=/Volumes/AgentWork/slip-helper/.build/review-175/e/mut/apply.py
cd "$W" || exit 1
for name in BASE "$@"; do
  if [ "$name" != BASE ]; then
    file=$(python3 -I -c "import json,sys;print(json.load(open('$G/mut/spec.json'))[sys.argv[1]]['file'])" "$name")
    python3 -I "$A" "$G/mut/spec.json" "$name" || { echo "$name APPLY-FAIL" >> $G/mut/probe_results.txt; continue; }
  fi
  $G/probe.sh zz_probe_175g $G/mut/probe6_$name.log "zzg_r6 --test-threads 1"
  [ "$name" != BASE ] && git checkout -- "$file"
  echo "$name done" >> $G/mut/probe_results.txt
done
echo ALLDONE >> $G/mut/probe_results.txt
