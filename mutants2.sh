#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208 && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-208b
B=/Volumes/AgentWork/slip-helper/.build/review-208/b
L=$B/mutants2.log
for m in "$@"; do
  out=$(python3 $B/mutate2.py $m 2>&1) || { echo "== $m APPLY-FAILED $out" >> $L; continue; }
  files=$(echo "$out" | sed 's/^applied [A-Z0-9]* //')
  s=$(date +%s)
  timeout 1200 cargo test -q -p slip_digest --lib --test depth_dag --test determinism --test rules --test api_keys --test owned_lists --test rule_use --test equal --no-fail-fast -- --skip zz_ > $B/mut2-$m.txt 2>&1
  rc=$?
  echo "== $m rc=$rc $(( $(date +%s)-s ))s $out" >> $L
  grep -E "^    [a-z_:0-9]+$|^error\[|could not compile|has been running" $B/mut2-$m.txt | sort -u | head -12 >> $L
  for f in $files; do git checkout -- crates/slip_digest/src/$f; done
  [ -z "$(git status --short | grep -v '^??')" ] || echo "!! revert failed" >> $L
done
echo EXIT >> $L
