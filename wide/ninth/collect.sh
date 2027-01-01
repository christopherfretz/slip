#!/usr/bin/env bash
# collect.sh ROOT OUT SLIP DIR WORKERS: wide/seventh/collect.sh with this pass's workers.py, and beside.md (the steps beside the
# eighth pass's, the workers and memory over the judgment). Reads only OUT.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; x="$here/../sixth"
ROOT="$(realpath "$1")" OUT="$(realpath "$2")" S="$(realpath "$3")" D="$(realpath -m "$4")" N="$5"
mkdir -p "$D"
bash "$x/collect.sh" "$ROOT" "$OUT" "$S" "$D" > /dev/null &
python3 -I "$x/shards.py" "$OUT" "$S" "$N" "$OUT/verdicts.json" > "$D/shards.txt" 2>&1
python3 -I "$x/judged.py" "$OUT/verdicts.json" "$ROOT" > "$D/judged.md" 2> "$D/judged.md.err" &
python3 -I "$here/workers.py" "$OUT" "$S" > "$D/workers.md" 2> "$D/workers.md.err" &
wait
python3 -I "$here/../seventh/beside.py" "$D/steps.md" "$here/../eighth/analysis/steps.md" "$OUT" 2> "$D/beside.md.err" |
  sed 's/Sixth:/Eighth:/g; s/Wall \/ sixth/Wall \/ eighth/; s/(sixth only)/(eighth only)/' > "$D/beside.md"
for f in "$D"/*; do sed -i "s|$ROOT/||g; s|$OUT/|OUT/|g" "$f"; done
find "$D" -name '*.err' -empty -delete
