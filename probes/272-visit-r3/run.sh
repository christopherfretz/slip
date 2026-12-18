#!/bin/bash
# Repro: std::visit alias substitution refuses the outcome tier (R3).
# Env: SLIP = slip binary, SRC = a directory holding t.cpp, OUT = an empty work directory, CXX = clang++ 19.
set -eu
: "${SLIP:?}" "${SRC:?}" "${OUT:?}" "${CXX:=clang++}"
cp "$(dirname "$0")/t.cpp" "$SRC/t.cpp"
printf '[{"directory": "%s", "file": "%s/t.cpp", "arguments": ["%s", "-std=c++17", "-c", "%s/t.cpp"]}]\n' \
  "$SRC" "$SRC" "$CXX" "$SRC" > "$OUT/cdb.json"
cd "$OUT"
# 1. Closed-world migration llvm -> mason.
SLIP_HARNESS=1 "$SLIP" migrate run --db "$OUT/cdb.json" --from llvm --to mason --store "$OUT/store" \
  --max-rounds 3 --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --summary "$OUT/summary.json" \
  --rounds-dir "$OUT/rounds" --relative-to "$SRC" -j 1 --closed-world --placement-assumptions \
  --owned "$SRC" --declared "$OUT/declared.decl"
plan=$(python3 -c "import json;print(json.load(open('$OUT/summary.json'))['plan'])")
ov=$(python3 -c "import json;print(json.load(open('$OUT/summary.json'))['overlay'])")
# 2. Fresh pre-image store, carrying the run's overlay and blobs (as the corpus harness does).
"$SLIP" parse --store "$OUT/vs" --plan "$(ls "$OUT"/store/plans/"$plan"* | head -1)" --owned "$SRC" -j 1
mkdir -p "$OUT/vs/overlays"
cp "$OUT/store/overlays/$ov.ovly" "$OUT/vs/overlays/"
cp -n "$OUT"/store/blobs/* "$OUT/vs/blobs/"
# 3. Verify the overlay image, round 1.
SLIP_HARNESS=1 "$SLIP" verify --plan "$plan" --store "$OUT/vs" --declared "$OUT/declared.decl" \
  --overlay "$ov" --findings 100000 --locate 1024 --report "$OUT/vr1.json" --round 1 -j 1 || true
grep -o '"outcome_verdict": "[a-z_]*"' "$OUT/vr1.json"
