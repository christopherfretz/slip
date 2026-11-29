#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c
M=/Volumes/AgentWork/slip-helper/.build/review-175/f/mut
A=/Volumes/AgentWork/slip-helper/.build/review-175/e/mut/apply.py
cd "$W" || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175f SLIP_REQUIRE_ALL=1
for name in "$@"; do
  file=$(python3 -I -c "import json,sys;print(json.load(open('$M/spec.json'))[sys.argv[1]]['file'])" "$name")
  python3 -I "$A" "$M/spec.json" "$name" || { echo "$name APPLY-FAIL"; git checkout -- "$file"; continue; }
  cargo test -p slip_refactor --test zz_probe_175f -- --nocapture --test-threads 1 > "$M/$name.probe.log" 2>&1
  git checkout -- "$file"
  echo "$name probe-done"
done
echo PROBEDONE
