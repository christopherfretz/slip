#!/usr/bin/env bash
# Cargo's runner for test binaries (CARGO_TARGET_<TRIPLE>_RUNNER, set by
# env.sh): runs one under a resident-memory watchdog, so that a runaway
# allocation kills that test binary and not the container.
#
#   SLIP_TEST_RSS_CAP_KB   the cap in KiB of resident memory, summed over the
#                          test binary, its children and their children;
#                          unset or 0: no watchdog, the binary is exec'ed.
#
# Not `ulimit -v`: the front end reserves 1 GiB stacks it does not touch, and
# `slip` sets its own address-space limit on its workers.
# `xtask` is exempt: it is the build driver and starts `slip`, whose workers
# have the product's own limits.
# No `set -e`: the statuses of reads and kills of processes that have just
# gone are expected here, and the binary's own status is passed on.
set -uo pipefail

case "$(basename "$1")" in
  xtask | xtask-*) exec "$@" ;;
esac
cap="${SLIP_TEST_RSS_CAP_KB:-0}"
case "$cap" in
  '' | 0) exec "$@" ;;
  *[!0-9]*)
    echo "capped-run: SLIP_TEST_RSS_CAP_KB is not a number: $cap" >&2
    exit 125
    ;;
esac

# Resident KiB of one process (0 when it is gone).
rss_of() {
  local k v _
  while read -r k v _; do
    if [ "$k" = VmRSS: ]; then
      echo "$v"
      return
    fi
  done 2>/dev/null <"/proc/$1/status"
  echo 0
}

# The process and its descendants to the given depth, one id per line. (The
# kernel's list has no final newline, so `read` reports end of file: its
# status is not the answer.)
tree_of() {
  local pid=$1 depth=$2 child kids=
  echo "$pid"
  [ "$depth" -gt 0 ] || return 0
  read -r kids 2>/dev/null <"/proc/$pid/task/$pid/children" || true
  for child in $kids; do
    tree_of "$child" $((depth - 1))
  done
}

# The process that started this runner (`cargo test`). When it is gone nobody
# reads the result, so the watchdog ends the test instead of leaving it running.
starter=$PPID

"$@" <&0 &
pid=$!
trap 'kill -TERM "$pid" 2>/dev/null' TERM INT HUP

(
  while kill -0 "$pid" 2>/dev/null && kill -0 "$$" 2>/dev/null; do
    pids=$(tree_of "$pid" 2)
    if ! kill -0 "$starter" 2>/dev/null; then
      echo "capped-run: $(basename "$1") (pid $pid): the process that started it is gone: killed" >&2
      for p in $pids; do
        kill -KILL "$p" 2>/dev/null
      done
      exit 0
    fi
    rss=0
    for p in $pids; do
      rss=$((rss + $(rss_of "$p")))
    done
    if [ "$rss" -gt "$cap" ]; then
      echo "capped-run: $(basename "$1") (pid $pid) and its children hold $rss KiB resident, over SLIP_TEST_RSS_CAP_KB=$cap: killed" >&2
      for p in $pids; do
        kill -KILL "$p" 2>/dev/null
      done
      exit 0
    fi
    sleep 0.5
  done
) &
watch=$!

wait "$pid"
status=$?
kill "$watch" 2>/dev/null
wait "$watch" 2>/dev/null
exit "$status"
