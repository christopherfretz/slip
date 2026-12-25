#!/usr/bin/env bash
# The slice run a review compares with base-figures.md: migrates LLVM's
# lib/Support and lib/Demangle from namespace llvm to mason with the judged
# engine, then builds and links the result. Run it from a Slip checkout:
#
#   <slot>/recipe/slice.sh
#
# It prints the result line, the kept run directory and the patch's size and
# checksum. The checkout stays clean: the history line goes to the work area.
set -euo pipefail
# RECIPE_DIR may name the recipe directory when this file is run as a copy.
. "${RECIPE_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)}/env.sh"

top="$(git rev-parse --show-toplevel)"
cd "$top"
sha="$(git rev-parse HEAD)"
out="$RECIPE_WORK/slice"
mkdir -p "$out"
log="$out/$(date -u +%Y%m%dT%H%M%SZ)-${sha:0:12}.log"

# A run leaves its patched copy of the sources read-only, and the next run in
# the same checkout then cannot delete it unless it is root (a defect of
# `xtask`, main e477b3f87). Drop this when `xtask` does it itself.
left="$(recipe_target_dir)/corpus-targets/lib-support-slice/migrated/src"
[ ! -d "$left" ] || chmod -R u+w "$left"

# `slip` takes a job slot for each worker itself, so it needs no -j.
args=(corpus target run lib-support-slice --judged-control --judge-rounds 40
  --keep --verify-timeout 3600 --history-dir "$out/history")
[ -x "$RECIPE_TM_JOBS" ] || args+=(-j "$RECIPE_FALLBACK_JOBS")

{
  echo "slice: $sha, front end $(git rev-parse HEAD:kiln)"
  [ -z "$(git status --porcelain --untracked-files=no)" ] || echo "slice: WARNING: the checkout has changes"
  cat "$RECIPE_FIXED/corpus-facts"
} | tee "$log"
rc=0
cargo xtask "${args[@]}" 2>&1 | tee -a "$log" || rc=$?
while IFS= read -r dir; do
  [ -f "$dir/final.patch" ] || continue
  {
    echo "patch: $dir/final.patch"
    echo "patch bytes: $(stat -c %s "$dir/final.patch")"
    echo "patch sha256: $(sha256sum <"$dir/final.patch" | cut -d' ' -f1)"
  } | tee -a "$log"
done < <(sed -n 's/^.*kept \(\/.*\)$/\1/p' "$log" | sort -u)
echo "log: $log"
exit "$rc"
