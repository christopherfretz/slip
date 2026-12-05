#!/bin/bash
# Review 287 r4 mutant runner. Run from the head worktree with env.sh sourced.
set -u
M=/Volumes/AgentWork/slip-helper/.build/review-287/r4/mut
K=crates/slip_digest/tests/head_coverage/k7-partial
out=$M/mut.txt
: > $out
for n in N3 droprep hostswap own1 own2; do
  files="$K/fixtures.rs $K/hosts.rs $K/d_member_x2_mx.cpp"
  echo "== $n" >> $out
  echo "before:"   >> $out; sha256sum $files >> $out
  git apply --unidiff-zero $M/$n.diff || { echo "APPLY FAILED" >> $out; continue; }
  echo "mutated:"  >> $out; for f in $files; do if [ -e $f ]; then sha256sum $f; else echo "absent  $f"; fi; done >> $out
  SLIP_TEST_ROOT=/build/slip-helper/zz-review-287r4 cargo test -p slip_digest --test head_coverage --no-fail-fast > $M/$n.log 2>&1
  echo "exit $?" >> $out
  grep -E '^test .* FAILED$|^test result' $M/$n.log >> $out
  git checkout -- $K
  echo "restored:" >> $out; sha256sum $files >> $out
done
SLIP_TEST_ROOT=/build/slip-helper/zz-review-287r4 cargo test -p slip_digest --test head_coverage > $M/restored.log 2>&1
echo "== restored run exit $?" >> $out; grep '^test result' $M/restored.log >> $out
echo DONE >> $out
