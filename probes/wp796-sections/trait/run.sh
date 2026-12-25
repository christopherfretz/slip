#!/bin/bash
# run.sh <new folder> [compiler] [optimisation]: the check that the comparison finds a changed trait.
# uses.cpp returns 5 before the move and 11 after it; plain.cpp is equal.
# Expected: "uses(): mov $0x5,%eax | mov $0xb,%eax", 2 pairs, 1 differs, exit code 1.
set -u
here=$(cd "$(dirname "$0")" && pwd); out=$1; cxx=${2:-g++-13}; opt=${3:--O2}
mkdir -p "$out" && out=$(cd "$out" && pwd)
python3 - "$here/before" "$cxx" > "$out/db.json" <<'P'
import json, sys
d, c = sys.argv[1:]
print(json.dumps([dict(directory=d, file=u, arguments=[c, "-std=c++23", "-I" + d, "-c", u]) for u in ("uses.cpp", "plain.cpp")]))
P
exec python3 "$here/../compare_units.py" --db "$out/db.json" --tree "$here/before" --after "$here/after" \
  --from legacy --to acme --compiler "$cxx" --flags="$opt" --out "$out/objects"
