#!/usr/bin/env bash
# listing runner: records the binary xtask chose and lists its tests under capped-run instead of running them
case "$(basename "$1")" in xtask | xtask-*) exec "$@" ;; esac
exe="$1"; shift
d=/build/slip-helper/zz-206c/logs/xt-list; mkdir -p "$d"
echo "$PWD $*" > "$d/$(basename "$exe").argv"
exec env SLIP_TEST_RSS_CAP_KB=6291456 /Volumes/AgentWork/slip-helper/scripts/capped-run.sh "$exe" --list
