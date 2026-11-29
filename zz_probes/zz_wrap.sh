#!/bin/sh
# zz_wrap.sh: outer cargo runner for the env-table rows. The test binary runs
# under capped-run (6 GiB), then sees exactly the row's environment: the outer
# runner var and cap are removed, and $ZZ_ROW (space-separated K=V) added.
exec env SLIP_TEST_RSS_CAP_KB=6291456 /Volumes/AgentWork/slip-helper/scripts/capped-run.sh \
  env -u SLIP_TEST_RSS_CAP_KB -u CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER -u ZZ_ROW $ZZ_ROW "$@"
