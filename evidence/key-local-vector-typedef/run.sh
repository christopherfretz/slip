#!/bin/bash
# Usage: run.sh <slip binary> <file.cpp>
# Builds a one-command compilation database for <file.cpp> in a scratch directory and runs
# `slip rename --from llvm::PowerOf2Ceil --to powerOf2Ceil` over it, then prints the tier line and the causes.
set -e
slip=$(realpath "$1"); src=$(realpath "$2")
d=$(mktemp -d); cp "$src" "$d/a.cpp"
cat > "$d/cc.json" <<J
[{"directory": "$d", "file": "$d/a.cpp", "arguments": ["clang++", "-std=c++17", "-c", "a.cpp", "-o", "a.o"]}]
J
"$slip" rename --from llvm::PowerOf2Ceil --to powerOf2Ceil --db "$d/cc.json" --owned "$d" --store "$d/store" \
  --allow-unparsed --allow-residue --patch "$d/p.patch" --report "$d/r.json" --findings 100 --locate 100 > "$d/r.log" 2>&1 || true
grep -E '^(verify|tier|finding)' "$d/r.log"
python3 -c "
import json; d = json.load(open('$d/r.json'))
print('not_waived', json.dumps(d.get('not_waived')))"
