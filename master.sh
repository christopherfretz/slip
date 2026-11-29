#!/bin/bash
G=/Volumes/AgentWork/slip-helper/.build/review-175/g
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-175g
export SLIP_REQUIRE_ALL=1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
cargo test -p slip_refactor --test zz_probe_175g -- --nocapture --test-threads 1 > $G/probe2.log 2>&1; echo "EXIT $?" >> $G/probe2.log
cargo test -p slip_refactor --test zz_probe_175f -- --nocapture --test-threads 1 > $G/probe_f.log 2>&1; echo "EXIT $?" >> $G/probe_f.log
: > $G/regress.txt
for a in "-p slip_reduce --test fold" "-p slip_refactor --test relocate_fold" "-p slip_refactor --test relocate_render" "-p slip_model --test migrate" "-p slip_cli --test pitfalls" "-p slip_digest --lib"; do
  n=$(echo "$a" | tr ' ' '_')
  cargo test $a > $G/regress.$n.log 2>&1
  echo "$a: exit $? $(grep -E '^test result' $G/regress.$n.log | tr '\n' ' ')" >> $G/regress.txt
done
echo ALLDONE >> $G/regress.txt
