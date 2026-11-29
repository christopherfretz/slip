#!/bin/bash
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c
M=/Volumes/AgentWork/slip-helper/.build/review-175/e/mut
cd "$W" || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175e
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
      refactor) args="-p slip_refactor --test relocate_fold";;
      render) args="-p slip_refactor --test relocate_render";;
      probe) args="-p slip_refactor --test zz_probe_175e -- --skip zze_q1_empty_inclusion_other_view --skip zze_q1_once_guard_other_namespace --skip zze_q1_one_text_nested_ns_macro_escape --skip zze_q1_one_text_nested_ns_policy";;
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
