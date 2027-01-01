#!/usr/bin/env bash
# rename-check.sh ROOT OUT SLIP OLD NEW KIND [more options of slip rename]
#
# wide/renames/rename.sh with `--patch OUT/rename.patch` in place of `--write`: the tree is not changed.
#
# One `slip rename --write` over all of clang in the wide stand-in, with a new
# store: `slip plan`, then the rename with every owned path. OUT must be new.
# OUT gets plan.txt, rename.out, rename.err, rename.time, samples.tsv,
# report.json and, when nothing was accepted, candidate.patch.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"; OUT="$(realpath -m "$2")"; S="$(realpath "$3")"; OLD="$4" NEW="$5" KIND="$6"; shift 6
declare -F tm_build >/dev/null || { echo "rename.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "rename.sh: $OUT exists" >&2; exit 2; }
what=(--from "$OLD" --to "$NEW" --kind "$KIND")
# Several renames in one run: OLD is @FILE (a file for --renames); NEW and KIND are then not read.
case "$OLD" in @*) what=(--renames "$(realpath "${OLD#@}")") ;; esac
mkdir -p "$OUT"; cd "$OUT"
owned=()
while read -r d; do owned+=(--owned "$d"); done < "$ROOT/wide/owned.txt"
export SLIP_HARNESS=1
t0=$(date +%s)
tm_build "$S" plan --db "$ROOT/wide/clang.json" --store "$OUT/store" > plan.txt 2> plan.err
plan="$(grep -oE '[0-9a-f]{64}' plan.txt | head -1)"
echo "plan $plan, $(($(date +%s) - t0)) s"
python3 -I "$here/../renames/watch-rename.py" "$S" "$OUT/store" samples.tsv top.pid 0 5 &
watcher=$!
rc=0
tm_build /usr/bin/time -v -o rename.time "$S" rename "${what[@]}" \
  --free-in llvm --patch "$OUT/rename.patch" --candidate-patch "$OUT/candidate.patch" --relative-to "$ROOT" \
  --plan "$plan" --store "$OUT/store" "${owned[@]}" --memory "${RENAME_MEMORY:-72G}" --report "$OUT/report.json" "$@" \
  > rename.out 2> rename.err || rc=$?
echo "exit $rc" | tee exit.txt
wait "$watcher" || true
