#!/usr/bin/env bash
# run-section.sh ROOT NAME OUT SLIP [--first N] [--stop-after MINUTES]
#
# One section of the wide stand-in through the public onboarding procedure
# (branch probes/onboarding, onboarding/first-look.md steps 2, 3 and A, then
# up-front.md step 1), as one command. The tool is built before (SLIP is its
# release binary, an absolute path).
#
#   ROOT   what make-wide.sh made; sections.py must have written ROOT/wide/sections
#   NAME   a section of ROOT/wide/sections/sections.json
#   OUT    a new directory outside ROOT/src and ROOT/build
#   --first N             the first N units of the section, by name order
#   --stop-after MINUTES  SIGTERM to the coordinating process then (default: never)
#
# A run that ends with a list or an error is a result: nothing is repeated.
# It prints a summary and leaves in OUT: result.txt, counts.txt, samples.tsv,
# parse.out, parse.err, migrate.log, summary.json, rounds/, store/.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ "$#" -ge 4 ] || { sed -n '2,20p' "${BASH_SOURCE[0]}" >&2; exit 2; }
ROOT="$(realpath "$1")"; NAME="$2"; OUT="$(realpath -m "$3")"; S="$(realpath "$4")"; shift 4
FIRST=0 STOP=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --first) FIRST="$2"; shift 2 ;;
    --stop-after) STOP="$2"; shift 2 ;;
    *) echo "run-section.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
declare -F tm_build >/dev/null || { echo "run-section.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "run-section.sh: $OUT exists: give a new directory" >&2; exit 2; }
mkdir -p "$OUT"
cd "$OUT"

# The kit, from the public branch, in OUT/onboarding.
top="$(git -C "$here" rev-parse --show-toplevel)"
git -C "$top" archive "${WIDE_KIT_REF:-origin/probes/onboarding}" onboarding | tar x -C "$OUT"
K="$OUT/onboarding"
git -C "$here" rev-parse "${WIDE_KIT_REF:-origin/probes/onboarding}" > kit-commit.txt

# The section: its database, namespaces and ownership.
python3 -I - "$ROOT" "$NAME" "$FIRST" <<'P'
import json, sys
root, name, first = sys.argv[1:4]
s = {x['name']: x for x in json.load(open(root + '/wide/sections/sections.json'))}[name]
db = json.load(open(root + '/wide/sections/' + s['database']))
db = db[:int(first)] if int(first) else db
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
now() { date +%s; }
say() { echo "$*" | tee -a result.txt; }
say "section $NAME: $UNITS units, $OLD -> $NEW, destination $DEST"

# first-look.md, step 2 is done by make-wide.sh (the compiler's own folder is
# in every command). Step 3: which library does the front end read?
python3 -I "$K/mkwhich.py" section.json "$K/which.cpp" which.json
tm_build "$S" parse --db which.json --store "$OUT/store-which" > which.out 2> which.err || true
say "library read: $(grep -o 'front_end_reads<[^>]*>' which.err | head -1)"

# Part A: the census.
t0=$(now)
rc=0; tm_build /usr/bin/time -v -o parse.time "$S" parse --db section.json --store "$OUT/store-a" > parse.out 2> parse.err || rc=$?
t1=$(now)
say "survey: exit $rc, $((t1 - t0)) s"
python3 -I "$K/counts.py" --parse-out parse.out --parse-err parse.err > counts-parse.txt || true

# Between A and B: a database without the units that do not parse.
python3 -I "$K/mkdb.py" section.json db-b.json /usr/bin/g++-13 parse.err | tee -a result.txt

# up-front.md, step 1. No -j (the job slots decide) and no compiler.
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
: > steps
python3 -I "$here/watch.py" "$S" "$OUT/store" samples.tsv coordinator.pid "$STOP" &
watcher=$!
t2=$(now)
rc=0
tm_build /usr/bin/time -v -o migrate.time "$S" migrate run --db db-b.json --from "$OLD" --to "$NEW" \
  --closed-world --placement-assumptions --judged-control --judge-rounds 3 --max-rounds 12 \
  --outcome-digest only \
  --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --steps "$OUT/steps" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" --memory 80G > migrate.log 2>&1 || rc=$?
t3=$(now)
say "pass: exit $rc, $((t3 - t2)) s"
wait "$watcher" || true

args=()
[ ! -s summary.json ] || args+=(--summary summary.json)
[ ! -s rounds/conflicts.json ] || args+=(--conflicts rounds/conflicts.json)
: > counts.txt
[ "${#args[@]}" -eq 0 ] || python3 -I "$K/counts.py" "${args[@]}" > counts.txt || true
python3 -I "$here/report.py" "$OUT" | tee -a result.txt
echo "store: $(du -sm "$OUT" | cut -f1) MiB" | tee -a result.txt
cat counts-parse.txt counts.txt
