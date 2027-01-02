#!/usr/bin/env bash
# run.sh SLIP WORK [JUDGMENTS]: each folder here is a program; `live.*` is owned, `dep.h` and `see.cpp` are not.
set -uo pipefail
R="${3:-1}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; S="$(realpath "$1")"; W="$(realpath -m "$2")"
for d in "$here"/*/; do
  n="$(basename "$d")"
  t="$W/$n"; mkdir -p "$t/src" "$t/out"; cp "$d"* "$t/src/"
  python3 - "$t/src" > "$t/src/compile_commands.json" <<'P'
import glob, json, sys
d = sys.argv[1]
print(json.dumps([dict(directory=d, file=f, arguments=["g++", "-std=c++20", "-c", f]) for f in sorted(glob.glob(d + '/*.cpp'))]))
P
  own=(); for f in "$t"/src/live.h "$t"/src/live.cpp; do [ -e "$f" ] && own+=(--owned "../src/$(basename "$f")"); done
  ( cd "$t/out" && SLIP_HARNESS=1 "$S" migrate run --db ../src/compile_commands.json --from legacy --to neu --placement-assumptions \
    --judged-control --judge-rounds "$R" --outcome-digest only --relative-to ../src "${own[@]}" \
    --unlisted-readonly --store store --patch final.patch \
    --vfs vfs.json --declared declared --rounds-dir rounds --summary summary.json --memory 4G > log 2>&1; echo "== $n: exit $?" )
  python3 - "$t/out/summary.json" <<'P'
import json, os, sys
def find(x, key):
    if isinstance(x, dict):
        if key in x: yield x[key]
        for v in x.values(): yield from find(v, key)
    elif isinstance(x, list):
        for v in x: yield from find(v, key)
try: s = json.load(open(sys.argv[1]))
except Exception as e: sys.exit(f"no summary: {e}")
for k in ("decided_by_records", "decided_by_digest", "decided_by_digest_over_records", "digest_equal_but_refused", "not_decided", "why_stopped"):
    for v in list(find(s, k))[:1]: print(f"   {k}: {v if not isinstance(v, (dict, list)) else len(v)}")
for u in list(find(s, "unpublished"))[:1]:
    for at in u["slots"] if u else []:
        b = open(at["path"], "rb").read(); print("   open slot:", os.path.basename(at["path"]), b.count(b"\n", 0, at["lo"]) + 1, b[at["lo"]:at["hi"]].decode())
P
  grep -hE "error:|conflict|collid|nothing is published|published" "$t/out/log" | sed "s|$t/||g" | cut -c1-220 | head -5
done
