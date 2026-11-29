#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-193
source /Volumes/AgentWork/slip-helper/scripts/env.sh
export SLIP_TEST_ROOT=/build/slip-helper/zz-193
D=/Volumes/AgentWork/slip-helper/.build/review-193/mut
L=$D/results.log
: > $L
python3 -I $D/mutants.py list | while read id file tests; do
  python3 -I $D/mutants.py apply $id >> $L 2>&1 || { echo "$id APPLYFAIL" >> $L; git checkout -- $file; continue; }
  for t in ${tests//,/ }; do
    crate=${t%%:*}; tf=${t##*:}
    cargo test -p $crate --test $tf > $D/$id-$tf.log 2>&1
    rc=$?
    fails=$(grep -E "^test .* FAILED$" $D/$id-$tf.log | sed 's/^test //; s/ ... FAILED//' | tr '\n' ' ')
    comp=$(grep -c "^error" $D/$id-$tf.log)
    echo "$id $crate/$tf rc=$rc compile_errors=$comp failed=[$fails]" >> $L
  done
  git checkout -- $file
  git status --short | grep -v zz_ >> $L
done
echo MUT-DONE >> $L
