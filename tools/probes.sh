#!/bin/bash
# usage: probes.sh LABEL DIR... -- copies probe dirs into tests/differ/_/, runs them (SLIP_DIGEST_ONLY=zz_), summarises, removes them
L=$1; shift; LOG=/Volumes/AgentWork/slip-helper/.build/review-106/d/logs/probes_$L
WT=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b
cd $WT && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-106d
mkdir -p $SLIP_TEST_ROOT
for d in "$@"; do cp -r $d crates/slip_digest/tests/differ/_/; done
SLIP_DIGEST_ONLY=zz_ timeout 1800 cargo test -p slip_digest --test differ > $LOG.log 2>&1; echo "rc=$?" >> $LOG.log
for d in "$@"; do git clean -fdxq crates/slip_digest/tests/differ/_/$(basename $d)/; done
python3 -I /Volumes/AgentWork/slip-helper/.build/review-106/d/tools/summ.py $LOG.log > $LOG.summ
echo PROBESDONE >> $LOG.summ
