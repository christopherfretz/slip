#!/bin/bash
# usage: dump.sh LABEL : dumps every unit digest of the equal, differ, indeterminate harnesses (one thread)
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-211
D=/Volumes/AgentWork/slip-helper/.build/review-211
cd $W || exit 1
export SLIP_TEST_ROOT=/build/slip-helper/zz-211
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
for h in ${HARNESSES:-equal differ indeterminate}; do
  SLIP_TEST_THREADS=1 SLIP_DIGEST_DUMP=1 cargo test -p slip_digest --test $h -- --exact $h --nocapture > $D/logs/dump-$1-$h.log 2>&1
  echo "### status $?" >> $D/logs/dump-$1-$h.log
done
echo DUMP-DONE > $D/logs/dump-$1.done
