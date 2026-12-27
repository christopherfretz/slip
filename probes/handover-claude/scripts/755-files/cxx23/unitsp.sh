#!/bin/bash
# units.sh with 5 calls at once, each into its own file
export SLIP_HARNESS=1; mkdir -p "$5"
python3 -c '
import json, sys
f = sorted({e["file"] for e in json.load(open(sys.argv[1])) if not e["file"].endswith((".S", ".s", ".asm"))})
for i in range(0,len(f),40): open(f"{sys.argv[2]}/{i//40:02}.args","w").write("\0".join(x for y in f[i:i+40] for x in ("--only", y))+"\0")' "$4" "$5"
ls "$5"/*.args | xargs -P 5 -I{} sh -c 'xargs -0 "$1" units --plan "$2" --store "$3" --fields < {} > {}.out 2> {}.err || echo "{} rc $?" >> "$4/bad"' sh "$1" "$2" "$3" "$5"
cat "$5"/*.out | sort -u > "$5/units.txt"
