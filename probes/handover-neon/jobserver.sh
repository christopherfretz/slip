#!/usr/bin/env bash
# GNU Make / Cargo / slip_exec FIFO jobserver helper.
#
# In GNU Make's jobserver protocol (and slip_exec::jobserver, spec/exec.md §3),
# each client owns 1 implicit token and acquires extra slots by reading bytes
# from the FIFO, returning each byte on release. Thus N total concurrent slots
# equals (N - 1) tokens preloaded into the FIFO.
#
# Usage:
#   scripts/jobserver.sh serve [TOTAL_SLOTS]   # default 24 (23 FIFO tokens + 1 implicit)
#   scripts/jobserver.sh status                # non-blocking token count check
#   scripts/jobserver.sh add <COUNT>           # atomically append COUNT tokens to live FIFO (safe while runs live)
set -euo pipefail

FIFO="${SLIP_JOBSERVER_FIFO:-/run/slip/jobserver.fifo}"
CMD="${1:-status}"
SLOTS="${2:-24}"

case "$CMD" in
  serve)
    if ! [[ "$SLOTS" =~ ^[0-9]+$ ]] || [ "$SLOTS" -lt 1 ]; then
      echo "jobserver: TOTAL_SLOTS must be >= 1, got '$SLOTS'" >&2
      exit 2
    fi
    TOKENS=$((SLOTS - 1))
    mkdir -p "$(dirname "$FIFO")"
    if [ ! -p "$FIFO" ]; then
      rm -f "$FIFO"
      mkfifo -m 0600 "$FIFO"
    fi
    exec python3 - "$FIFO" "$TOKENS" "$SLOTS" <<'PY'
import errno, os, signal, sys, time

fifo, tokens, slots = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
# Hold O_RDWR so the FIFO stays open and never discards tokens when all clients exit.
fd = os.open(fifo, os.O_RDWR | os.O_NONBLOCK)
# Drain any stale bytes before loading exact token count.
while True:
    try:
        chunk = os.read(fd, 4096)
        if not chunk:
            break
    except OSError as e:
        if e.errno in (errno.EAGAIN, errno.EWOULDBLOCK):
            break
        raise
if tokens > 0:
    os.write(fd, b"+" * tokens)
print(f"jobserver: serving {fifo} with {tokens} FIFO tokens (+ 1 implicit = {slots} total slots)", flush=True)

stop = False
def _handle(_sig, _frame):
    global stop
    stop = True

signal.signal(signal.SIGTERM, _handle)
signal.signal(signal.SIGINT, _handle)
while not stop:
    time.sleep(60)
os.close(fd)
PY
    ;;
  status)
    if [ ! -p "$FIFO" ]; then
      echo "jobserver: $FIFO does not exist (not running)" >&2
      exit 1
    fi
    exec python3 - "$FIFO" <<'PY'
import errno, os, sys

fifo = sys.argv[1]
fd = os.open(fifo, os.O_RDWR | os.O_NONBLOCK)
buf = bytearray()
while True:
    try:
        chunk = os.read(fd, 4096)
        if not chunk:
            break
    except OSError as e:
        if e.errno in (errno.EAGAIN, errno.EWOULDBLOCK):
            break
        raise
    buf.extend(chunk)
if buf:
    os.write(fd, bytes(buf))
os.close(fd)
n = len(buf)
print(f"jobserver: {fifo} has {n} idle FIFO tokens (+ 1 implicit = {n + 1} total slots)")
PY
    ;;
  add)
    COUNT="${2:-}"
    if ! [[ "$COUNT" =~ ^[0-9]+$ ]] || [ "$COUNT" -lt 1 ] || [ "$COUNT" -gt 256 ]; then
      echo "jobserver: add COUNT must be in 1..256, got '$COUNT'" >&2
      exit 2
    fi
    if [ ! -p "$FIFO" ]; then
      echo "jobserver: $FIFO does not exist (not running)" >&2
      exit 1
    fi
    exec python3 - "$FIFO" "$COUNT" <<'PY'
import os, sys

fifo, count = sys.argv[1], int(sys.argv[2])
# Single write <= PIPE_BUF (4096) is POSIX-atomic and safe while runs are alive.
fd = os.open(fifo, os.O_WRONLY | os.O_NONBLOCK)
written = os.write(fd, b"+" * count)
os.close(fd)
print(f"jobserver: atomically added {written} FIFO tokens to {fifo}")
PY
    ;;
  *)
    echo "usage: $0 {serve [TOTAL_SLOTS]|status|add <COUNT>}" >&2
    exit 2
    ;;
esac
