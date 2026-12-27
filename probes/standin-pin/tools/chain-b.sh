#!/usr/bin/env bash
# start B-short as soon as A-short has ended; hard stop at 03:10 UTC
S=RUNS
until [ -e $S/a-short/end-reason ] && ! ps -eo args | grep -q '^[^ ]*release/slip '; do sleep 1; done
left=$(( $(date -u -d '2026-12-27 03:10' +%s) - $(date +%s) ))
JOBS=8 exec $S/run-standin-2.sh b-short CHECKOUTS/tool-b 8 $left
