#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/review-247 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && SLIP_TEST_ROOT=/build/slip-helper/zz-review-247 cargo test -p slip_digest --test rules 2>&1 | grep -E "^test result|FAILED|panicked" | head -20
echo "=== baseline done"
cd zz_review-247-cxx && python3 -I mutants.py RoGateGuard NoOnceMark OnceMarkAlways OnceOrdered G3Ungated GuardOwnedTarget
