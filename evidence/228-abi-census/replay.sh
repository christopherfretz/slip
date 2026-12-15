#!/usr/bin/env bash
# Reuse a retained corpus run. The original sources, compile commands and
# pinned resources must still exist at the paths recorded in its PLAN.
set -euo pipefail
if [[ $# != 7 ]]; then
    echo "usage: $0 probe-slip keep plan-id overlay-id original-kiln-resource new-output-dir jobs" >&2
    exit 2
fi
slip=$1
keep=$2
plan=$3
overlay=$4
resource=$5
out=$6
jobs=$7
mkdir "$out"
out=$(cd "$out" && pwd)
mkdir "$out/abi"
cp -a "$keep/verify-store" "$out/store"
SLIP_HARNESS=1 KILN_RESOURCE_DIR="$resource" SLIP_ABI_CENSUS_DIR="$out/abi" \
    "$slip" verify --plan "$plan" --store "$out/store" \
    --declared "$keep/declared.decl" --overlay "$overlay" \
    --harness-selection "$keep/verify-observers" --round 228 -j "$jobs" \
    --findings 100000 --locate 16 --report "$out/report.json" >"$out/verify.log" 2>&1 || status=$?
python3 "$(dirname "$0")/summarize.py" "$out/abi" "$out/changed.tsv" >"$out/summary.tsv"
selected=$(awk '$1 == "selected" { print $2; exit }' "$out/verify.log")
paired=$(awk '$1 == "observers_with_both_sides" { print $2; exit }' "$out/summary.tsv")
if [[ -z $selected || $paired != "$selected" ]]; then
    printf 'ABI census captured both sides for %s of %s selected observers. See %s.\n' \
        "${paired:-0}" "${selected:-unknown}" "$out/verify.log" >&2
    exit 2
fi
exit "${status:-0}"
