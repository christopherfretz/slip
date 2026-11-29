#!/bin/bash
# usage: passes.sh LOG [harness]: lists probes not reported as failing
H=${2:-equal}
D=/Volumes/AgentWork/slip-helper/.build/review-211
for n in $(ls $D/probes); do grep -q "^$H/_/zz_r_$n:" $D/logs/$1.log || echo "PASS $n"; done
