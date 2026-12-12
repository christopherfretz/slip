#!/bin/bash
# Usage: run.sh <repro-dir>   (env: SLIP = slip binary, CXX = clang++)
# Runs `slip migrate run` on <repro-dir>/src under the rule in <repro-dir>/rule
# (`<from> <to>`) and <repro-dir>/policy.txt, with src/dep read-only when present,
# in a scratch copy, then prints each refused site of every round with its text.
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
  --owned "$src" "${ro[@]}" --policy "$dir/policy.txt" --store "$work/store" --patch "$work/final.patch" \
  --vfs "$work/vfs.json" --declared "$work/declared.decl" --summary "$work/summary.json" \
  --relative-to "$src" > "$work/out.txt" 2>&1 || true
for pe in "$work"/store/pins-explain.*; do
  [ -e "$pe" ] || continue
  echo "round ${pe##*.}:"
  { grep '^site' "$pe" || true; } | while IFS=$'\t' read -r _ _ reason path lo hi rest; do
    text=$(dd if="$path" bs=1 skip="$lo" count=$((hi - lo)) 2>/dev/null)
    echo "  $reason ${path#"$src"/}+$lo..$hi '$text' ${rest##*$'\t'}"
  done
done
echo "stop_reason: $(grep -o '"stop_reason": *"[a-z_]*"' "$work/summary.json" | tail -1 || echo '?')"
echo "scratch: $work"
