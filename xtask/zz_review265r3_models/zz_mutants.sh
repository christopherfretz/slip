#!/bin/bash
# review-265r3 mutant runner: apply, run, restore (git checkout), check hashes.
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-265r3 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r3
L=/Volumes/AgentWork/slip-helper/.build/review-265/r3/logs/mut
mkdir -p $L
OUT=/Volumes/AgentWork/slip-helper/.build/review-265/r3/logs/mutants.txt
M="python3 -I xtask/zz_review265r3_models/zz_review265r3_mutate.py"
run() { # name, then commands separated by ';;'
  local name=$1; shift
  local files; files=$($M --hash $name | awk -F' [|] ' '{print $2}' | tr '\n' ' ')
  local hashes; hashes=$($M --hash $name | tr '\n' ' ')
  local before; before=$(sha256sum $files | awk '{print $1}' | tr '\n' ' ')
  $M $name > /dev/null || { echo "$name | apply failed" >> $OUT; return; }
  local mut; mut=$(sha256sum $files | awk '{print $1}' | tr '\n' ' ')
  local i=0 res=""
  while [ $# -gt 0 ]; do
    i=$((i+1)); local cmd=$1; shift
    bash -c "$cmd" > $L/$name.$i.log 2>&1; local rc=$?
    res="$res [$cmd => rc=$rc: $(grep -E '^test result|^error\[E[0-9]+\]|metered:|panicked at|FAILED|^failures:' $L/$name.$i.log | grep -v '^failures:$' | head -4 | tr '\n' ' ')]"
  done
  git checkout -- $files
  local after; after=$(sha256sum $files | awk '{print $1}' | tr '\n' ' ')
  echo "$name | files $files | before $before | mutated $mut | restored $after | $res" >> $OUT
}
DL="cargo test -p slip_digest --lib"
run WA-store-impl "$DL --no-run"
run TAKE-discard2 "$DL --no-run"
run WA-chain-rescan "$DL wp235_mf2_chain"
run NO-bind-scopes-both "$DL wp265_scope"
run NO-bind-scopes-pop "$DL wp265_scope"
run NO-bind-scopes-names "$DL wp265_scope"
run RT-chain "$DL wp235_mf2_chain" "cargo test -p slip_digest --test rules wp180_fr3"
run RT-expr "$DL wp235_mf1_expr" "cargo test -p slip_digest --test rules wp180_fr3"
run K-deliver "$DL wp235" "cargo test -p xtask --test metered_boundary wp265_counted"
run K-rebind "cargo test -p xtask --test metered_boundary wp265_counted"
run ROOT-dotted "cargo xtask lint"
run ROOT-quoted "cargo xtask lint"
run STD-rename "cargo xtask lint"
run STD-optional "cargo xtask lint"
run M-all-features "cargo test -p xtask --test metered_boundary wp265_cargo"
run M-core-alloc "cargo test -p xtask --test metered_boundary --test lint" "cargo xtask lint"
run M-custom-build "cargo test -p xtask --test metered_boundary --test lint" "cargo xtask lint"
run M-attr-derive "cargo test -p xtask --test lint s3_metered_kernel_syntax"
echo DONE >> $OUT
