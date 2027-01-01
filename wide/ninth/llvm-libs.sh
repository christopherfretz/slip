#!/usr/bin/env bash
# llvm-libs.sh ROOT WORK: LLVM's own libraries, which no clang name reaches, built before the run starts.
#
# g++ 13 refuses a few of LLVM's files at -std=c++23 (they return a parameter declared `&&` as an lvalue reference, which
# C++23 made an error). The header is one the run reads, so it is not edited: such an OBJECT is compiled with -std=c++20 by its own
# command otherwise, and listed in WORK/std20.txt. Nothing of clang is compiled here.
set -uo pipefail
declare -F tm_build >/dev/null || { echo "source the recipe env.sh first" >&2; exit 2; }
ROOT="$(realpath "$1")" B="$(realpath "$1")/build" W="$(realpath -m "$2")"; mkdir -p "$W"; : > "$W/std20.txt"
for turn in 1 2 3 4 5 6; do
  tm_build make -C "$B" -f CMakeFiles/Makefile2 -k --output-sync=target lib/all third-party/unittest/all > "$W/libs.$turn.log" 2>&1; rc=$?
  grep -oE '^make\S*: \*\*\* \[.*: \S+\.o\] ' "$W/libs.$turn.log" | sed 's/.*: //; s/\] $//' | sort -u > "$W/failed"
  echo "turn $turn: exit $rc, objects that failed $(wc -l < "$W/failed")"
  [ "$rc" != 0 ] && [ -s "$W/failed" ] || break
  python3 -I - "$B" "$W/failed" > "$W/std20.sh" <<'P'
import json, sys
b, want = sys.argv[1], set(open(sys.argv[2]).read().split())
for e in json.load(open(b + '/compile_commands.json')):
    if e['output'] in want:
        o = b + '/' + e['output']
        c = e['command'].replace('-std=c++23', '-std=c++20')
        print('(cd %s && %s -MD -MT %s -MF %s.d) && echo %s' % (e['directory'], c, e['output'], o, e['output']))
P
  tm_build xargs -d '\n' -P 8 -I{} sh -c '{}' < "$W/std20.sh" >> "$W/std20.txt" 2> "$W/std20.err"
done
tm_build make -C "$B" -k --output-sync=target LLVMTestingSupport LLVMTestingAnnotations > "$W/testing.log" 2>&1; echo "test support: exit $?"
echo "objects compiled with -std=c++20: $(sort -u "$W/std20.txt" | wc -l)"
