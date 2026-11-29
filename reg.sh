#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-188
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-188b
mkdir -p $SLIP_TEST_ROOT
for t in "slip_cli --test gstr" "slip_digest --lib" "slip_digest --test relaxed" "slip_verify --test relaxed" "slip_model --test editset" "slip_model --test editset_properties" "slip_apply --test compose" "slip_apply --test write" "slip_apply --test patch" "slip_verify --lib"; do
  echo "=== $t"
  cargo test -p $t 2>&1 | grep -E "^test result|FAILED|panicked|error(\[|:)" | head -20
done
echo REGDONE
