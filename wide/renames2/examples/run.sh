#!/usr/bin/env bash
# run.sh SLIP PROGRAM WORK [NAME...]      `slip rename` of clang::NAME to NAME_clang over the units of one small program
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
S="$(realpath "$1")"; P="$here/$2"; W="$(realpath -m "$3")"; shift 3
mkdir "$W"; mkdir "$W/src"; cp "$P"/* "$W/src/"; cd "$W"
python3 -I - "$W" <<'PY'
import glob, json, os, sys
w = sys.argv[1]
json.dump([{"directory": w, "file": f, "output": f + ".o", "arguments": [
    "/usr/bin/g++-13", "--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13", "-std=gnu++23", "-c", f, "-o", f + ".o"]}
    for f in sorted(glob.glob(w + "/src/*.cpp"))], open(w + "/db.json", "w"))
PY
for n in "$@"; do echo "rename clang::$n ${n}_clang class"; done > names
SLIP_HARNESS=1 "$S" rename --renames names --free-in llvm --db db.json --owned "$W/src" --store "$W/store" \
  --patch out.patch --candidate-patch candidate.patch --relative-to "$W" 2>&1 | grep -E '^(state|refus|rename|slip: result|finding)' | sed "s|$W/||g"
