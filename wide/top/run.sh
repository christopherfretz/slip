#!/usr/bin/env bash
# run.sh ROOT SECTION N OUT SLIP [--spread M] [--stay NAME]
#        [--stop-after-judgment]
#
# One judged pass over the first N units of SECTION to its end, with the command
# of wide/profile/pass.sh, and a profiler on the COORDINATING process alone.
#   --spread M              N units spread evenly over the first M, not the first N
#   --stay NAME             the steps file holds the line `stay NAME`
#   --stop-after-judgment   interrupts the run when the first judgment is recorded
# OUT gets: section.json, coordinator.tsv, clock.json, perf.data, migrate.log,
# migrate.time, summary.json, rounds/, store/, final.patch, result.txt.
# Then: steps.py SLIP OUT.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ "$#" -ge 5 ] || { sed -n '2,14p' "${BASH_SOURCE[0]}" >&2; exit 2; }
ROOT="$(realpath "$1")"; NAME="$2"; N="$3"; OUT="$(realpath -m "$4")"; S="$(realpath "$5")"; shift 5
SPREAD=0 STAY= STOP=
while [ "$#" -gt 0 ]; do
  case "$1" in
    --spread) SPREAD="$2"; shift 2 ;;
    --stay) STAY="$2"; shift 2 ;;
    --stop-after-judgment) STOP=--stop-after-judgment; shift ;;
    *) echo "run.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
declare -F tm_build >/dev/null || { echo "run.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "run.sh: $OUT exists: give a new directory" >&2; exit 2; }
mkdir -p "$OUT"
cd "$OUT"
python3 -I - "$ROOT" "$NAME" "$N" "$SPREAD" <<'P'
import json, sys
root, name, n, spread = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
s = {x['name']: x for x in json.load(open(root + '/wide/sections/sections.json'))}[name]
db = json.load(open(root + '/wide/sections/' + s['database']))
db = [db[i * spread // n] for i in range(n)] if spread else db[:n]
json.dump(db, open('section.json', 'w'), indent=0)
open('section.env', 'w').write('OLD=%s\nNEW=%s\nDEST=%s\nUNITS=%d\n' % (s['from'], s['to'], s['destination'], len(db)))
with open('owned.txt', 'w') as f:
    for d in s['owned']:
        f.write('%s/%s\n' % (root, d))
P
. ./section.env
ownership=()
while read -r d; do
  ownership+=(--owned "$d")
  [ ! -d "$d" ] || ownership+=(--unobserved "$d")
done < owned.txt
echo "$NAME, $UNITS units, $OLD -> $NEW, destination $DEST, spread $SPREAD, stay ${STAY:-nothing}" | tee result.txt
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
: > steps
[ -z "$STAY" ] || echo "stay $STAY" > steps
python3 -I "$here/watch-top.py" "$S" "$OUT" $STOP &
watcher=$!
rc=0
tm_build /usr/bin/time -v -o migrate.time "$S" migrate run --db section.json --from "$OLD" --to "$NEW" \
  --closed-world --placement-assumptions --judged-control --max-rounds 12 \
  --outcome-digest only \
  --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --steps "$OUT/steps" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" --memory 9G > migrate.log 2>&1 || rc=$?
wait "$watcher" || true
patch=none; [ ! -s final.patch ] || patch="$(stat -c %s final.patch) bytes"
echo "exit $rc; patch $patch; $(grep -E 'Elapsed' migrate.time | sed 's/.*): //') wall" | tee -a result.txt
