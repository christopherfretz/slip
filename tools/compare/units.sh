#!/bin/bash
# bash units.sh <slip> <plan id> <store> <compile_commands.json> > units.txt
# `slip units` takes at most 64 commands a call: ask in groups and join the lines. <slip> must be the binary that made the plan.
set -eo pipefail
export SLIP_HARNESS=1
python3 -c '
import json, sys
f = sorted({e["file"] for e in json.load(open(sys.argv[1])) if not e["file"].endswith((".S", ".s", ".asm"))})
print("\0".join(x for y in f for x in ("--only", y)), end="\0")' "$4" | xargs -0 -n 80 "$1" units --plan "$2" --store "$3" --fields | sort -u
