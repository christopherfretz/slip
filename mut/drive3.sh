#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180d
L=/Volumes/AgentWork/slip-helper/.build/review-180/d/mut/rt3
mkdir -p $L
cargo test -p slip_digest -p slip_cli --no-run > $L/build.log 2>&1; echo "EXIT $?" >> $L/build.log
ZZ_MUT=TRACE cargo test --no-fail-fast -p slip_digest --test rules --test inert --test owned_lists --test zz_review180d -- --nocapture --skip cost > $L/trace.digest.log 2>&1; echo "EXIT $?" >> $L/trace.digest.log
ZZ_MUT=TRACE cargo test --no-fail-fast -p slip_digest --lib -- --nocapture > $L/trace.lib.log 2>&1; echo "EXIT $?" >> $L/trace.lib.log
ZZ_MUT=TRACE cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers --test owned_lists --test pitfalls --test verify -- --nocapture > $L/trace.cli.log 2>&1; echo "EXIT $?" >> $L/trace.cli.log
echo "trace done" >> $L/progress
ZZ_MUT=HIDEALL cargo test --no-fail-fast -p slip_digest --test rules --test inert --test owned_lists --test zz_review180d -- --skip cost > $L/HIDEALL.digest.log 2>&1; echo "EXIT $?" >> $L/HIDEALL.digest.log
ZZ_MUT=HIDEALL cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers --test owned_lists > $L/HIDEALL.cli.log 2>&1; echo "EXIT $?" >> $L/HIDEALL.cli.log
echo "HIDEALL done" >> $L/progress
ZZ_MUT=D_nolate cargo test --no-fail-fast -p slip_digest --lib late_tests > $L/D_nolate.late.log 2>&1; echo "EXIT $?" >> $L/D_nolate.late.log
ZZ_MUT=D_nolate cargo test --no-fail-fast -p slip_digest --test rules > $L/D_nolate.digest.log 2>&1; echo "EXIT $?" >> $L/D_nolate.digest.log
echo ALLDONE >> $L/progress
