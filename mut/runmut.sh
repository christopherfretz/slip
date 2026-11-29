#!/bin/bash
# usage: runmut.sh MUTANT... : each mutant against equal, differ, operands, indeterminate (non-zz), stopping at the first kill
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211
D=/Volumes/AgentWork/slip-helper/.build/review-211
cd $W || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-211
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
for m in "$@"; do
  L=$D/mut/$m.log
  : > $L
  python3 -I $D/mut/mutants.py $m >> $L 2>&1 || { echo "$m APPLY-FAILED" >> $D/mut/results.txt; git checkout -- crates/slip_digest/src; continue; }
  res="SURVIVED"
  for h in equal differ operands indeterminate; do
    cargo test -p slip_digest --test $h > $D/mut/$m-$h.log 2>&1
    st=$?
    if grep -q "error\[E\|could not compile" $D/mut/$m-$h.log; then res="BUILD-FAILED"; break; fi
    if [ $st -ne 0 ]; then res="KILLED by $h"; break; fi
  done
  if [ "$res" = "SURVIVED" ]; then
    cargo test -p slip_digest --lib > $D/mut/$m-lib.log 2>&1 && true || res="KILLED by lib"
  fi
  echo "$m $res" >> $D/mut/results.txt
  git checkout -- crates/slip_digest/src
done
git status --short >> $D/mut/results.txt
echo MUT-DONE >> $D/mut/results.txt
