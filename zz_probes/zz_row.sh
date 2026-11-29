#!/usr/bin/env bash
# usage: zz_row.sh <tag> <mode: bare|envsh> <ZZ_ROW string> <cargo test args...>
tag=$1; mode=$2; row=$3; shift 3
L=/build/slip-helper/zz-206c/logs
W=/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206c
P=/build/slip-helper/zz-206c/probes
TR=/build/slip-helper/zz-206c/testroot-$tag
rm -f $L/row-$tag.log $L/row-$tag.done
mkdir -p $TR
ls -d /tmp/slip-xtask-* /tmp/xtask-ci-out-* 2>/dev/null | sort > $L/row-$tag.tmp-before
cd $W
if [ "$mode" = bare ]; then
  TC=/Volumes/AgentWork/slip-helper/.toolchain
  env -i HOME=/root PATH=$TC/cargo/bin:/usr/local/bin:/usr/bin:/bin RUSTUP_HOME=$TC/rustup CARGO_HOME=$TC/cargo \
    CARGO_TARGET_DIR=/build/slip-helper/target-rev-206c CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_PIPELINING=false \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=$P/zz_wrap.sh ZZ_ROW="$row" \
    cargo test "$@" > $L/row-$tag.log 2>&1
  rc=$?
else
  source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
  export SLIP_TEST_ROOT=$TR
  export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=$P/zz_wrap.sh
  export ZZ_ROW="CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/Volumes/AgentWork/slip-helper/scripts/capped-run.sh SLIP_TEST_RSS_CAP_KB=6291456 $row"
  cargo test "$@" > $L/row-$tag.log 2>&1
  rc=$?
fi
ls -d /tmp/slip-xtask-* /tmp/xtask-ci-out-* 2>/dev/null | sort > $L/row-$tag.tmp-after
find $TR -mindepth 1 -maxdepth 2 > $L/row-$tag.testroot-after
echo "rc=$rc" > $L/row-$tag.done
