#!/bin/bash
# heavy.sh <command...>: runs a compiling command (cargo build / test / clippy) in one of SLIP_HEAVY_SLOTS compile slots, which all
# worktrees of the machine share. `cargo test` compiles in its slot, gives it back, and runs the tests in one of SLIP_TEST_SLOTS test
# slots. Waiting commands get slots in the order they came; HEAVY_FIRST=1 goes ahead of both queues.
# Not for corpus runs: they take job tokens themselves. Never put `timeout` around it and never kill it while it compiles: the
# job tokens of a killed cargo are lost for every build of the machine.
[ -n "${SLIP_WORK:-}" ] || . "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
L=$SLIP_WORK/locks
while [ -e "$L/drain" ]; do sleep 5; done   # touch this file to hold back new builds
slot() { # <kind> <count> <seconds between tries> [<lock to stand back for>]: takes one lock on fd 9
  while :; do
    if [ -n "${4:-}" ] && ! flock -n -x "$4" true 9>&- 6>&-; then sleep "$3" 6>&-; continue; fi
    for s in $(seq 1 "$2"); do exec 9>"$L/$1.$s"; flock -n 9 && return; exec 9>&-; done
    sleep "$3" 6>&-
  done
}
queued() { # <kind> <count> <queue> [<lock to stand back for>]
  if [ -z "${HEAVY_FIRST:-}" ]; then exec 6>"$L/$3"; flock 6; slot "$1" "$2" 2 "${4:-}"; exec 6>&-; else slot "$1" "$2" 1; fi
}
[ -n "${HEAVY_FIRST:-}" ] || renice -n 5 -p $$ >/dev/null
t0=$SECONDS; queued heavy "$SLIP_HEAVY_SLOTS" queue
echo "[heavy.sh] slot $s after $((SECONDS - t0)) s: $*" >&2
if [[ " $* " == *" cargo test "* && " $* " != *" --no-run "* ]]; then
  pre=(); for a in "$@"; do [ "$a" = -- ] && break; pre+=("$a"); done
  "${pre[@]}" --no-run || exit $?
  exec 9>&-; t0=$SECONDS
  if [ -n "${HEAVY_FIRST:-}" ]; then exec 7>"$L/testfirst"; flock -s 7; queued test "$SLIP_TEST_SLOTS" testqueue; exec 7>&-
  else queued test "$SLIP_TEST_SLOTS" testqueue "$L/testfirst"; fi
  echo "[heavy.sh] compiled, test slot $s after $((SECONDS - t0)) s" >&2
fi
"$@"
