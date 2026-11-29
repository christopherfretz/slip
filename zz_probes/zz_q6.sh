#!/usr/bin/env bash
Z=/build/slip-helper/zz-206c; L=$Z/logs
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206c
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=$Z/testroot-q6; mkdir -p $SLIP_TEST_ROOT
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=$Z/probes/zz_wrap.sh
export ZZ_ROW="CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/Volumes/AgentWork/slip-helper/scripts/capped-run.sh SLIP_TEST_RSS_CAP_KB=6291456"
cargo test -p xtask -p slip_exec --no-fail-fast > $L/q6a.log 2>&1; echo "q6a $?" >> $L/q6.done
cargo test -p slip_cli --test pitfalls --no-fail-fast > $L/q6b.log 2>&1; echo "q6b $?" >> $L/q6.done
echo Q6END >> $L/q6.done
