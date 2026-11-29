#!/usr/bin/env bash
# usage: zz_real.sh <tag> <cmd...>   runs in the rev-206 worktree under env.sh, private SLIP_TEST_ROOT,
# with the sampler on, writing logs/<tag>.log and logs/<tag>.sample, and logs/<tag>.done
tag=$1; shift
L=/build/slip-helper/zz-206b/logs
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206 && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-206b/testroot; mkdir -p "$SLIP_TEST_ROOT"
python3 -I /build/slip-helper/zz-206b/probes/zz_sample2.py $$ $L/$tag.sample &
s=$!
start=$(date +%s.%N)
"$@" > $L/$tag.log 2>&1
rc=$?
end=$(date +%s.%N)
sleep 0.3; kill $s 2>/dev/null
echo "$tag exit $rc wall $(python3 -c "print(round($end - $start,1))")" > $L/$tag.done
