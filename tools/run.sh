#!/bin/bash
# usage: run.sh LOGNAME [harness=equal] [filter-prefix]
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211
D=/Volumes/AgentWork/slip-helper/.build/review-211
LOG=$D/logs/$1.log
H=${2:-equal}
F=${3:-}
cd $W || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-211
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
python3 -I $D/tools/copy.py in $H "$F"
SLIP_DIGEST_ONLY=zz_r_ cargo test -p slip_digest --test $H -- --exact $H > $LOG 2>&1
echo "### status $?" >> $LOG
python3 -I $D/tools/copy.py out $H
echo RUN-DONE >> $LOG
