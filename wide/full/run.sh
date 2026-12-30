#!/usr/bin/env bash
# run.sh ROOT OUT SLIP STOP_AT [PARSE_ERR|- [N]]
#
# ONE judged pass over all four clang sections of the wide stand-in as one
# migration (join.py), with the command of wide/profile/pass.sh. No --memory
# and no worker count: the tool takes its budget from the container's limit and
# a job slot for each worker. A profiler and a watcher on the top process.
#   STOP_AT  time of day (date +%s) at which the run is interrupted; 0: never
#   PARSE_ERR  standard error of `slip parse` over the joined database: the
#            units it names as refused are left out
#   N        only N units, spread evenly (to try the scripts)
# OUT gets: section.json, owned.txt, coordinator.tsv, samples.tsv, clock.json,
# perf.data, migrate.log, migrate.time, rounds/, store/, result.txt.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ "$#" -ge 4 ] || { sed -n '2,15p' "${BASH_SOURCE[0]}" >&2; exit 2; }
ROOT="$(realpath "$1")"; OUT="$(realpath -m "$2")"; S="$(realpath "$3")"; STOP_AT="$4"; ERR="${5:--}"; N="${6:-0}"
[ "$ERR" = - ] || ERR="$(realpath "$ERR")"
declare -F tm_build >/dev/null || { echo "run.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "run.sh: $OUT exists: give a new directory" >&2; exit 2; }
mkdir -p "$OUT"
cd "$OUT"
python3 -I "$here/join.py" "$ROOT" "$OUT" $([ "$ERR" = - ] || echo "$ERR") | tee result.txt
[ "$N" = 0 ] || python3 -I -c 'import json, sys
n, db = int(sys.argv[1]), json.load(open("section.json"))
json.dump([db[i * len(db) // n] for i in range(n)], open("section.json", "w"), indent=0)' "$N"
ownership=()
while read -r d; do
  ownership+=(--owned "$d")
  [ ! -d "$d" ] || ownership+=(--unobserved "$d")
done < owned.txt
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
: > steps
echo "start $(date -u +%H:%M:%S) UTC, $(date +%s)" | tee -a result.txt
python3 -I "$here/watch-full.py" "$S" "$OUT" "$STOP_AT" &
watcher=$!
rc=0
tm_build /usr/bin/time -v -o migrate.time "$S" migrate run --db section.json --from clang --to llvm \
  --closed-world --placement-assumptions --judged-control --max-rounds 12 \
  --outcome-digest only \
  --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --steps "$OUT/steps" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" > migrate.log 2>&1 || rc=$?
wait "$watcher" || true
echo "exit $rc; end $(date -u +%H:%M:%S) UTC" | tee -a result.txt
