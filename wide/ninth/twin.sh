#!/usr/bin/env bash
# twin.sh ROOT TWIN: a copy of the stand-in with its build folder that builds by itself: every text file of the build folder that
# holds ROOT's path gets TWIN's instead, and keeps its time. TWIN must have as many characters as ROOT, so no line changes its length.
# For a trial of build.sh on the unmoved tree, and to see whether a test that fails after the move fails before it too.
set -euo pipefail
ROOT="$(realpath "$1")" TWIN="$(realpath -m "$2")"
[ "${#ROOT}" = "${#TWIN}" ] || { echo "the two paths differ in length" >&2; exit 2; }
[ ! -e "$TWIN" ] || { echo "$TWIN exists" >&2; exit 2; }
cp -a "$ROOT" "$TWIN"
rm -rf "$TWIN/wide"
find "$TWIN/.git/worktrees" -mindepth 1 -delete 2>/dev/null || true
grep -rlIZ --exclude='*.o' --exclude='*.a' --exclude='*.cpp' -F "$ROOT" "$TWIN/build" | python3 -I -c '
import os, sys
a, b = os.fsencode(sys.argv[1]), os.fsencode(sys.argv[2])
n = 0
for p in sys.stdin.buffer.read().split(b"\0"):
    if p:
        s = os.stat(p); t = open(p, "rb").read().replace(a, b)
        open(p, "wb").write(t); os.utime(p, ns=(s.st_atime_ns, s.st_mtime_ns)); n += 1
print("files with the path:", n)' "$ROOT" "$TWIN"
