#!/usr/bin/env bash
# collect.sh NAME SLIP_BIN : counts and scrubbed logs of a run into the notes branch (no push)
set -euo pipefail
source WORKSPACE/project-recipe/env.sh >/dev/null
S=$RECIPE_WORK/standin O=$S/$1 B=$2 P=$RECIPE_WORK/wp-816/probes/probes/standin-pin
export SLIP_HARNESS=1; mkdir -p "$P/$1" "$O/an"
python3 "$RECIPE_DIR/count_accepted.py" --slip "$B" --store "$O/store" --rounds-dir "$O/rounds" --jobs 3 > "$O/an/count_accepted.txt"
python3 "$S/rows.py" "$B" "$O/store" "$O/an/rows.json" > "$O/an/rows-summary.txt"
n=$(python3 -c 'import json,sys;print(len(json.load(open(sys.argv[1]))))' "$O/an/rows.json")
for j in $(seq 1 "$n"); do python3 "$S/top.py" "$O/an/rows.json" "$j" 25; echo; done > "$O/an/places.txt"
python3 "$S/only.py" "$O/an/rows.json" > "$O/an/hashing.txt"
for f in "$O"/an/{count_accepted,rows-summary,places,hashing}.txt "$O"/{migrate.log,time.txt,memory.tsv,judgment-start.tsv,end-reason,tool.txt,start,end} "$O"/store/stay-explain.*; do
  [ ! -s "$f" ] || "$S/scrub.sh" < "$f" > "$P/$1/$(basename "$f")"; done
"$S/scrub.sh" < "$O/an/rows.json" | gzip -9n > "$P/$1/rows.json.gz"
for f in run-standin.sh run-standin-2.sh chain-b.sh collect.sh rows.py top.py only.py side.py moved.py sample_memory.py; do "$S/scrub.sh" < "$S/$f" > "$P/tools/$f"; done
cat "$O/an/count_accepted.txt" "$O/end-reason"
