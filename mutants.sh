#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208 && source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-208
R=/Volumes/AgentWork/slip-helper/.build/review-208
L=$R/mutants.log
for m in "$@"; do
  out=$(python3 $R/mutate.py $m 2>&1) || { echo "== $m APPLY-FAILED $out" >> $L; continue; }
  s=$(date +%s)
  cargo test -q -p slip_digest --lib --test determinism --test rules --test api_keys --test owned_lists --test records --test rule_use --no-fail-fast > $R/mut-$m.txt 2>&1
  rc=$?
  echo "== $m rc=$rc $(( $(date +%s)-s ))s $out" >> $L
  grep -E "^    [a-z_:0-9]+$|^error\[|could not compile" $R/mut-$m.txt | sort -u | head -12 >> $L
  git checkout -- crates/slip_digest/src
  [ -z "$(git status --short crates/slip_digest/src | grep -v zz_208)" ] || echo "!! revert failed" >> $L
done
echo EXIT >> $L
