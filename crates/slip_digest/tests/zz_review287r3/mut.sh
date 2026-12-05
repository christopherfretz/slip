#!/usr/bin/env bash
# Review 287 r3 mutants. Run with env.sh sourced.
set -u
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-287r3
K=crates/slip_digest/tests/head_coverage/k7-partial
R=/Volumes/AgentWork/slip-helper/.build/review-287/r3/mut
Z=/build/slip-helper/zz-review-287r3
OUT=$R/mut.txt
: > $OUT
sh() { if [ -e "$1" ]; then sha256sum "$1" | cut -c1-64; else echo absent; fi; }
f=$K/prove-clang.sh
for m in r3a-no-baseline-guard r3b-no-presence-guard r3c-m10-underscore o1-reexclude-builtins o2-no-werror-builtin o3-no-ifndef o4-no-werror-redef; do
  b=$(sh $f); cp $R/$m.sh $f; mm=$(sh $f)
  SLIP_TEST_ROOT=$Z cargo test -q -p slip_digest --test k7_partial_clang > $R/mut-$m.log 2>&1; st=$?
  msg=$(grep -E '^    [a-z_0-9]+$|test result' $R/mut-$m.log | tr '\n' ' ')
  git checkout -q -- $f
  echo "$m exit=$st before=$b mutated=$mm after=$(sh $f) :: $msg" >> $OUT
done
git status --short >> $OUT
echo finished >> $OUT
