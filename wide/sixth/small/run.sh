#!/usr/bin/env bash
# run.sh SLIP WORK: each small program as the large run was made, with one judgment; prints the end and the image's error.
set -uo pipefail
U="${3:-}" # the folder of googletest (third-party/unittest of the tree), for the typed-fixture programs
R="${4:-1}" # judgments
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; S="$(realpath "$1")"; W="$(realpath -m "$2")"
for d in "$here"/*/; do
  n="$(basename "$d")"; for v in with without; do
  [ "$v" = with ] || [ "$n" = nested-stayer ] || continue
  t="$W/$n-$v"; mkdir -p "$t/src" "$t/out"; cp "$d"* "$t/src/"; [ "$v" = with ] || : > "$t/src/steps"
  python3 - "$t/src" ${U:+-I$U/googletest/include -I$U/googletest -DGTEST_NO_LLVM_SUPPORT=1} > "$t/src/compile_commands.json" <<'P'
import glob, json, os, sys
d = sys.argv[1]
print(json.dumps([dict(directory=d, file=f, arguments=["g++", "-std=c++20"] + sys.argv[2:] + ["-c", f]) for f in sorted(glob.glob(d + '/*.cpp'))]))
P
  ( cd "$t/out" && SLIP_HARNESS=1 "$S" migrate run --db ../src/compile_commands.json --from legacy --to neu --placement-assumptions \
    --judged-control --judge-rounds "$R" --outcome-digest only --relative-to ../src --owned ../src/res.h --owned ../src/base.h --owned ../src/m.cpp \
    $([ ! -f ../src/other.cpp ] || echo --owned ../src/other.cpp) --unlisted-readonly --steps ../src/steps --store store --patch final.patch \
    --vfs vfs.json --declared declared --rounds-dir rounds --summary summary.json --memory 4G > log 2>&1; echo "== $n, $v the steps file: exit $?" )
  grep -hE "error:|expected namespace|conflict|published|refus" "$t/out/log" | sed "s|$t/src/||g" | cut -c1-260 | head -5
  grep -hE '^[+-][^+-]' "$t/out/final.patch" 2>/dev/null | head -12
  done
done
