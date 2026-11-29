#!/usr/bin/env bash
P=/build/slip-helper/zz-206c/probes
$P/zz_row.sh bare bare "" -p xtask --no-fail-fast
$P/zz_row.sh true-aarch64 envsh "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true" -p xtask --no-fail-fast
$P/zz_row.sh true-x86 envsh "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true" -p xtask --no-fail-fast
$P/zz_row.sh cap0 envsh "SLIP_TEST_RSS_CAP_KB=0" -p xtask --no-fail-fast
$P/zz_row.sh jobs0 envsh "SLIP_CI_JOBS=0" -p xtask --no-fail-fast
$P/zz_row.sh combo envsh "SLIP_CI_JOBS=0 SLIP_TEST_RSS_CAP_KB=0 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/bin/true" -p xtask --no-fail-fast
$P/zz_row.sh poison envsh "SLIP_CI_JOBS=nope SLIP_CI_EST_RSS_KB=nope SLIP_TEST_RSS_CAP_KB=nope SLIP_BLESS=1 CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu MAKEFLAGS=--jobserver-auth=fifo:/nonexistent/zz CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER=/nonexistent/runner CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=/nonexistent/runner" -p xtask --test ci --test test_runner --no-fail-fast
echo ALLROWS > /build/slip-helper/zz-206c/logs/rows.done
