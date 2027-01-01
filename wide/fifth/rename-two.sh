#!/usr/bin/env bash
# rename-two.sh ROOT OUT SLIP STOP_MINUTES NAME[:KIND]...
#
# wide/renames2/rename.sh for several names over one plan: one `slip plan`, then for each NAME
# `slip rename --from clang::NAME --to NAME_clang --write`, each with SIGTERM to its top process after
# STOP_MINUTES (the plan is not in them). A run that writes makes the plan old, so the script ends after it.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(realpath "$1")"; OUT="$(realpath -m "$2")"; S="$(realpath "$3")"; STOP="$4"; shift 4
declare -F tm_build >/dev/null || { echo "source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "$OUT exists" >&2; exit 2; }
mkdir -p "$OUT"; cd "$OUT"
owned=()
while read -r d; do owned+=(--owned "$d"); done < "$ROOT/wide/owned.txt"
export SLIP_HARNESS=1
t0=$(date +%s)
tm_build "$S" plan --db "$ROOT/wide/clang.json" --store "$OUT/store" > plan.txt 2> plan.err
plan="$(grep -oE '[0-9a-f]{64}' plan.txt | head -1)"
echo "plan $plan, $(($(date +%s) - t0)) s"
for x in "$@"; do
  name="${x%%:*}" kind=(); case "$x" in *:*) kind=(--kind "${x#*:}") ;; esac
  t1=$(date +%s) rc=0
  python3 -I "$here/../renames/watch-rename.py" "$S" "$OUT/store" "$name.tsv" "$name.pid" "$STOP" 5 & watcher=$!
  tm_build /usr/bin/time -v -o "$name.time" "$S" rename --from "clang::$name" --to "${name}_clang" "${kind[@]}" \
    --free-in llvm --write --candidate-patch "$OUT/$name.candidate.patch" --relative-to "$ROOT" \
    --plan "$plan" --store "$OUT/store" "${owned[@]}" --memory 72G --report "$OUT/$name.json" \
    > "$name.out" 2> "$name.err" || rc=$?
  kill "$watcher" 2>/dev/null || true; wait "$watcher" || true
  echo "$name: exit $rc, $(($(date +%s) - t1)) s$(grep -q SIGTERM "$name.tsv" 2>/dev/null && echo ', stopped')"
  [ -z "$(git -C "$ROOT" status --porcelain)" ] || { echo "$name: the tree was written"; break; }
done
