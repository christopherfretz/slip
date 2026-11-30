#!/bin/bash
# baseline suites, one cargo at a time
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-172s2fu2 && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review172s2fu2/troot
L=/Volumes/AgentWork/slip-helper/.build/review-172/s2fu2/base; mkdir -p $L
for t in "slip_reduce --lib" "slip_reduce --test existing" "slip_digest --test rules" "slip_cli --lib" "slip_cli --test enumerate" "slip_cli --test declare" "slip_cli --test verify_job" "slip_cli --test pitfalls"; do
  n=$(echo $t | tr ' ' '_'); timeout 3000 cargo test -p $t > $L/$n.log 2>&1; echo "$t rc=$? $(grep -E '^test result' $L/$n.log | tr '\n' ' ')"
done
