#!/bin/bash
# Runs each mutant in turn; one cargo at a time.
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c
M=/Volumes/AgentWork/slip-helper/.build/review-175/d/mut
cd "$W" || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
RES=$M/results.txt
for name in "$@"; do
  file=$(python3 -I -c "import json,sys;print(json.load(open('$M/spec.json'))[sys.argv[1]]['file'])" "$name")
  tests=$(python3 -I -c "import json,sys;print(json.load(open('$M/spec.json'))[sys.argv[1]]['tests'])" "$name")
  python3 -I "$M/apply.py" "$M/spec.json" "$name" || { echo "$name APPLY-FAIL" >> "$RES"; git checkout -- "$file"; continue; }
  verdict="SURVIVED"
  for t in ${tests//,/ }; do
    case $t in
      reduce) args="-p slip_reduce --test fold";;
      model) args="-p slip_model --test migrate";;
      refactor) args="-p slip_refactor --test relocate_fold";;
      growth) args="-p slip_refactor --test relocate_fold fold_mf2_openings_linear_growth_1600_vs_6400 -- --nocapture";;
      probe) args="-p slip_refactor --test zz_probe_175d -- --nocapture --test-threads 1";;
    esac
    log=$M/$name.$t.log
    cargo test $args > "$log" 2>&1
    st=$?
    if [ $st -ne 0 ]; then
      if grep -q "^error\[\|^error: could not compile" "$log"; then verdict="COMPILE-ERROR($t)"; else
        failed=$(grep -E "^    [a-z_0-9:]+$" "$log" | tr -d ' ' | tr '\n' ' ')
        verdict="KILLED($t: $failed)"; fi
      break
    fi
  done
  echo "$name $verdict" >> "$RES"
  git checkout -- "$file"
done
echo "ALLDONE $*" >> "$RES"
