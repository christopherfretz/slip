#!/usr/bin/env bash
# run.sh SLIP WORK [JUDGMENTS]: wide/sixth/small/run.sh for the programs of this folder
set -uo pipefail
R="${3:-1}" # judgments
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; S="$(realpath "$1")"; W="$(realpath -m "$2")"
for d in "$here"/*/; do
  n="$(basename "$d")"
  t="$W/$n"; mkdir -p "$t/src" "$t/out"; cp "$d"* "$t/src/"
  python3 - "$t/src" > "$t/src/compile_commands.json" <<'P'
import glob, json, os, sys
d = sys.argv[1]
print(json.dumps([dict(directory=d, file=f, arguments=["g++", "-std=c++20"] + sys.argv[2:] + ["-c", f]) for f in sorted(glob.glob(d + '/*.cpp'))]))
P
  ( cd "$t/out" && SLIP_HARNESS=1 "$S" migrate run --db ../src/compile_commands.json --from legacy --to neu --placement-assumptions \
    --judged-control --judge-rounds "$R" --outcome-digest only --relative-to ../src --owned ../src/res.h --owned ../src/m.cpp \
    --unlisted-readonly --store store --patch final.patch \
    --vfs vfs.json --declared declared --rounds-dir rounds --summary summary.json --memory 4G > log 2>&1; echo "== $n: exit $?" )
  grep -hE "error:|expected namespace|conflict|published|refus" "$t/out/log" | sed "s|$t/src/||g" | cut -c1-260 | head -5
  grep -hE '^[+-][^+-]' "$t/out/final.patch" 2>/dev/null | head -12
done
