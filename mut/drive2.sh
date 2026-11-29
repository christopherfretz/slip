#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180d
L=/Volumes/AgentWork/slip-helper/.build/review-180/d/mut/rt2
mkdir -p $L
# 1. trace, no mutant
ZZ_MUT=TRACE cargo test --no-fail-fast -p slip_digest --test rules --test inert --test owned_lists --test zz_review180d -- --nocapture --skip cost > $L/trace.digest.log 2>&1; echo "EXIT $?" >> $L/trace.digest.log
ZZ_MUT=TRACE cargo test --no-fail-fast -p slip_digest --lib -- --nocapture > $L/trace.lib.log 2>&1; echo "EXIT $?" >> $L/trace.lib.log
ZZ_MUT=TRACE cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers --test owned_lists --test pitfalls --test verify -- --nocapture > $L/trace.cli.log 2>&1; echo "EXIT $?" >> $L/trace.cli.log
echo "trace done" >> $L/progress
# 2. every early match held back: output must not change
ZZ_MUT=HIDEALL cargo test --no-fail-fast -p slip_digest --test rules --test inert --test owned_lists --test zz_review180d -- --skip cost > $L/HIDEALL.digest.log 2>&1; echo "EXIT $?" >> $L/HIDEALL.digest.log
ZZ_MUT=HIDEALL cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers --test owned_lists > $L/HIDEALL.cli.log 2>&1; echo "EXIT $?" >> $L/HIDEALL.cli.log
echo "HIDEALL done" >> $L/progress
# 3. c7 at both sites
ZZ_MUT=c7 ZZ_MUT2=c7b cargo test --no-fail-fast -p slip_digest --test rules > $L/c7c7b.digest.log 2>&1; echo "EXIT $?" >> $L/c7c7b.digest.log
echo "c7c7b done" >> $L/progress
# 4. M_stolen with e09
ZZ_MUT=M_stolen cargo test --no-fail-fast -p slip_digest --test rules > $L/M_stolen.digest.log 2>&1; echo "EXIT $?" >> $L/M_stolen.digest.log
echo "M_stolen done" >> $L/progress
# 5. x1c, base and D_nodefer
ZZ_MUT=none cargo test -p slip_cli --test ownership_observers zz_d_x1 -- --nocapture > $L/x1c.base.log 2>&1; echo "EXIT $?" >> $L/x1c.base.log
ZZ_MUT=D_nodefer cargo test -p slip_cli --test ownership_observers zz_d_x1 -- --nocapture > $L/x1c.nodefer.log 2>&1; echo "EXIT $?" >> $L/x1c.nodefer.log
echo ALLDONE >> $L/progress
