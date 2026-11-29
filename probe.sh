#!/bin/bash
# usage: probe.sh LOG DIR [ONLY]
D=/Volumes/AgentWork/slip-helper/.build/review-122/d
export ZZ_DIR=$2 ZZ_ONLY=${3:-}
$D/run.sh $1 cargo test -p slip_digest --lib zz_probe -- --nocapture
python3 -I $D/judge.py $D/logs/$1.log > $D/logs/$1.judge
