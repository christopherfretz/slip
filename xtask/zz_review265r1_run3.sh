#!/bin/bash
# Re-check 1 of WP-265 (probe): lint-binary CPU split, and the zz lint shapes again.
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-265r1 || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-review-265r1
export TIMEFORMAT='real=%R user=%U sys=%S'
L=/Volumes/AgentWork/slip-helper/.build/review-265/r1/logs
t() { local name=$1; shift; { time "$@" > $L/$name.log 2>&1 ; } 2>> $L/$name.log; echo "$name: $(grep -E '^test result' $L/$name.log | tr '\n' ' ') $(grep real= $L/$name.log)"; }
t c3-zzlint cargo test -p xtask --test zz_review265r1_lint -- --nocapture
grep '^ZZ' $L/c3-zzlint.log
for rep in 1 2; do
  t c3-real-$rep cargo test -p xtask --test lint s3_metered_real_sources_clean
  t c3-rest-$rep cargo test -p xtask --test lint -- --skip s3_metered_real_sources_clean
done
echo DONE
