#!/usr/bin/env bash
# collect.sh ROOT OUT SLIP DIR DIRECTIVES WORKERS [READER...]
#
# wide/sixth/collect.sh, and beside it the stored verdicts (shards.py, judged.py of the sixth pass) and the workers of the
# judgment (workers.py). READER: readers whose worker's history is asked for; those that the comparison could not check are
# added by themselves. Reads only OUT. The parts are independent and run side by side.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; x="$here/../sixth"
ROOT="$(realpath "$1")" OUT="$(realpath "$2")" S="$(realpath "$3")" D="$(realpath -m "$4")" R="$5" N="$6"; shift 6
mkdir -p "$D"
bash "$x/collect.sh" "$ROOT" "$OUT" "$S" "$D" "$R" &
python3 -I "$x/shards.py" "$OUT" "$S" "$N" "$OUT/verdicts.json" > "$D/shards.txt" 2>&1
python3 -I "$x/judged.py" "$OUT/verdicts.json" "$ROOT" > "$D/judged.md" 2> "$D/judged.md.err" &
mapfile -t no < <(python3 -I -c '
import json, sys
for r in json.load(open(sys.argv[1]))["rows"]:
    if (r["verdict"] or {}).get("kind") == "unverifiable":
        print(r["main"].split("/src/")[-1])' "$OUT/verdicts.json")
python3 -I "$here/workers.py" "$OUT" "$S" "$@" "${no[@]}" > "$D/workers.md" 2> "$D/workers.md.err" &
wait
for f in shards.txt judged.md workers.md judged.md.err workers.md.err; do sed -i "s|$ROOT/||g; s|$OUT/|OUT/|g" "$D/$f"; done
find "$D" -name '*.err' -empty -delete
