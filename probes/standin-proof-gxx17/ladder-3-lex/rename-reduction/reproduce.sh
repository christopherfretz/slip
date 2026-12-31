#!/usr/bin/env bash
# Pass a fixture and a new directory. Return the rename's exit status.
set -eu
export SLIP_HARNESS=1
mkdir -- "$2"
cp -- "$1" "$2/case.cpp"
cd -- "$2"
python3 - <<'PY'
import json, os
args = ["g++-13", "-std=gnu++23", "-c", "case.cpp"]
with open("compile_commands.json", "w") as f:
    json.dump([dict(directory=os.getcwd(), file="case.cpp", arguments=args)], f)
PY
g++-13 -std=gnu++23 -fsyntax-only case.cpp
slip plan --db "$PWD/compile_commands.json" --store "$PWD/store" >plan.log
plan=$(awk '$1=="plan" {print $2}' plan.log)
test "${#plan}" = 64
rc=0
slip rename --from legacy::Widget --to Widget_legacy --kind class --free-in acme \
  --candidate-patch "$PWD/edits.patch" --relative-to "$PWD" --plan "$plan" \
  --store "$PWD/store" --owned "$PWD/case.cpp" --report "$PWD/report.json" \
  --findings 100000 --locate 100000 --memory 9G >rename.log 2>&1 || rc=$?
grep -E '^(state |verify:|tier |spellings:|renamed |decided by records:)' rename.log
exit "$rc"
