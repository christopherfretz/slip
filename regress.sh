#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175e
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
D=/Volumes/AgentWork/slip-helper/.build/review-175/e
: > $D/regress.txt
for a in "-p slip_reduce --test fold" "-p slip_refactor --test relocate_fold" "-p slip_refactor --test relocate_render" "-p slip_model --test migrate" "-p slip_cli --test pitfalls" "-p slip_digest --lib"; do
  n=$(echo "$a" | tr ' ' '_')
  cargo test $a > $D/regress.$n.log 2>&1
  echo "$a: exit $? $(grep -E '^test result' $D/regress.$n.log | tr '\n' ' ')" >> $D/regress.txt
done
echo ALLDONE >> $D/regress.txt
