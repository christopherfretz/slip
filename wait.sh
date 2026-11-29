#!/bin/bash
# usage: wait.sh <logname> [seconds]
L=/Volumes/AgentWork/slip-helper/.build/review-180/e/logs/$1.log
T=${2:-570}
timeout $T bash -c "until grep -q '=== DONE' '$L' 2>/dev/null; do sleep 5; done"
grep -E "^test result|=== DONE|FAILED|panicked" "$L" | head -40
