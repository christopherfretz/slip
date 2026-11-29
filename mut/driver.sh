#!/bin/bash
B=/Volumes/AgentWork/slip-helper/.build/review-172/b/mut
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c
cd $W && source /Volumes/AgentWork/slip-helper/scripts/env.sh
for id in "$@"; do
  L=$B/mut-$id.log
  out=$(python3 -I $B/apply.py "$id") || { echo "$id APPLYFAIL $out" >> $B/summary.txt; continue; }
  g=${out%% *}; f=${out#* }
  echo "applied $id $out" > $L
  git diff --stat >> $L
  rc=0
  if [ "$g" = M ]; then
    timeout 1800 cargo test -p slip_model --no-fail-fast --test owned_lists >> $L 2>&1 || rc=$?
  else
    timeout 1800 cargo test -p slip_digest --no-fail-fast --lib owned_lists >> $L 2>&1 || rc=$?
    timeout 2400 cargo test -p slip_digest --no-fail-fast --test owned_lists --test inert --test rules --test map >> $L 2>&1 || rc=$((rc==0 ? $? : rc))
  fi
  git checkout -- "$f"
  ce=$(grep -c "^error\[" $L)
  failed=$(grep -E "^test .* FAILED$" $L | sed 's/^test //; s/ \.\.\. FAILED//' | tr '\n' ' ')
  echo "$id rc=$rc compile_errors=$ce failed: $failed" >> $B/summary.txt
done
echo ALLDONE >> $B/summary.txt
