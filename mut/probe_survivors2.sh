#!/bin/bash
# Baseline probe run, then each surviving mutant against the zz_probe_175d suite.
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c
M=/Volumes/AgentWork/slip-helper/.build/review-175/d/mut
cd "$W" || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
OUT=$M/survivors2.txt
cargo test -p slip_refactor --test zz_probe_175d zzd_mut -- --nocapture --test-threads 1 > $M/probe2.baseline.log 2>&1
echo "baseline exit $?" >> $OUT
for name in "$@"; do
  file=$(python3 -I -c "import json,sys;print(json.load(open('$M/spec.json'))[sys.argv[1]]['file'])" "$name")
  python3 -I "$M/apply.py" "$M/spec.json" "$name" || { echo "$name APPLY-FAIL" >> $OUT; git checkout -- "$file"; continue; }
  cargo test -p slip_refactor --test zz_probe_175d zzd_mut -- --nocapture --test-threads 1 > $M/probe2.$name.log 2>&1
  echo "$name exit $?" >> $OUT
  git checkout -- "$file"
done
echo ALLDONE >> $OUT
