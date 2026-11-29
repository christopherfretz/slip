#!/bin/bash
T=/Volumes/AgentWork/slip-helper/.build/review-106/d/tools
WT=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b
cd $T && MUT_LIB=1 python3 -I mutate.py D9 | sed 's/^/lib2 /'
F=$(python3 -I $T/mutapply.py "X13+SW-M3+SW-M4") || exit 1
cd $WT && source /Volumes/AgentWork/slip-helper/scripts/env.sh && export SLIP_TEST_ROOT=/build/slip-helper/zz-106d
timeout 2400 cargo test -p slip_digest --test differ --test equal --test indeterminate --no-fail-fast > $T/../mut/X13combo.log 2>&1; echo "combo rc=$?"
git checkout -- $F && echo reverted
grep -E "^(differ|equal|indeterminate)/[^:]+:" $T/../mut/X13combo.log | cut -d: -f1 | sort -u
echo SEQ2DONE
