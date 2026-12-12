#!/bin/bash
# Usage: verify.sh <shape-dir>   (env: SLIP = slip binary, CXX = clang++)
# Closed-world `slip migrate run` on <shape-dir>/src (src/dep read-only when
# present), then the corpus harness's judge: `slip parse` of the migration plan
# into a fresh store and `slip verify --root <pre> --post <post>`.
set -euo pipefail
dir=$(cd "$1" && pwd)
SLIP=${SLIP:-slip}; CXX=${CXX:-clang++}
work=$(mktemp -d); cp -r "$dir/src" "$work/src"; src="$work/src"
read -r from to < "$dir/rule"
units=$(cd "$src" && find . -name '*.cpp' -not -path './dep/*' | sed 's|^\./||' | sort)
{ echo "["; sep=""
  for u in $units; do
    printf '%s  {"directory": "%s", "file": "%s/%s", "arguments": ["%s", "-std=c++20", "-I%s", "-c", "%s/%s"]}' \
      "$sep" "$src" "$src" "$u" "$CXX" "$src" "$src" "$u"; sep=$',\n'
  done; printf '\n]\n'; } > "$src/compile_commands.json"
ro=(); [ -d "$src/dep" ] && ro=(--readonly "$src/dep")
SLIP_HARNESS=1 "$SLIP" migrate run --from "$from" --to "$to" -j 1 --db "$src/compile_commands.json" \
  --owned "$src" "${ro[@]}" --closed-world --policy "$dir/policy.txt" --store "$work/store" \
  --patch "$work/final.patch" --vfs "$work/vfs.json" --declared "$work/declared.decl" \
  --summary "$work/summary.json" --relative-to "$src" > "$work/out.txt" 2>&1
cp -r "$src" "$work/post"; (cd "$work/post" && patch -s -p0 < "$work/final.patch")
plan=$(python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['plan'])" "$work/summary.json")
SLIP_HARNESS=1 "$SLIP" parse --store "$work/vstore" --plan "$work/store/plans/$plan.plan" \
  --owned "$src" "${ro[@]}" -j 1 > "$work/parse.txt" 2>&1
SLIP_HARNESS=1 "$SLIP" verify --plan "$plan" --round 1 --store "$work/vstore" --declared "$work/declared.decl" \
  --root "$src" --post "$work/post" --findings 1000 --report "$work/report.json" -j 1 > "$work/verify.txt" 2>&1 || true
python3 -c "import json,sys; d=json.load(open(sys.argv[1])); print('verdict:', d['verdict'], 'closed_world:', d['closed_world'], 'findings:', d['findings'].get('total'))" "$work/report.json"
cat "$work/final.patch"
echo "scratch: $work"
