#!/bin/bash
# usage: waitrun.sh <log> <cargo args...>  (runs in background, waits on EXIT= line)
log=$1
rm -f "/Volumes/AgentWork/slip-helper/.build/review-191/b/$log"
( /Volumes/AgentWork/slip-helper/.build/review-191/b/run.sh "$@" & )
timeout 580 bash -c "until grep -q '^EXIT=' /Volumes/AgentWork/slip-helper/.build/review-191/b/$log 2>/dev/null; do python3 -c 'import time; time.sleep(3)'; done"
f=/Volumes/AgentWork/slip-helper/.build/review-191/b/$log
grep -E "^test result|FAILED|panicked|^EXIT=|error(\[|:)" "$f" | head -30
