#!/usr/bin/env bash
# run.sh ROOT OUT SLIP PARSE_ERR|- [--stop-after MINUTES] [--spread N] --added UNITS.json
# wide/ninth/run.sh with two changes: the added units (added-units.py) are appended to the database, and the steps file is
# this directory's: that of wide/fifth and three renames. The added units are not owned.
# who.py of the seventh pass records which worker process judged which reader.
#
#
# ONE judged pass over all four clang sections of the wide stand-in as one
# migration: every unit of clang selected, all of clang owned, `clang` ->
# `llvm`, one judgment, then the list. After wide/full/run.sh of
# probes/wide-full (the join, the ownership) with the pass command of
# wide/run-section-80g.sh (the public kit's), and:
#   --memory 88G        the workers together (the sixth pass: 72G); the top process is not in it
#   --judge-rounds 3    up to three judgments (the seventh pass: 1), then the list
#   no profiler; wide/watch.py samples every 10 s and sends SIGTERM (never
#   SIGKILL) to the top process at --stop-after
# No -j: the job slots decide.
#
#   ROOT       what make-wide.sh made; sections.py must have written ROOT/wide/sections
#   OUT        a new directory outside ROOT/src and ROOT/build
#   PARSE_ERR  standard error of survey.sh's `slip parse`: the units it names
#              as refused are left out
#   --spread N only N units, spread evenly (to try the scripts)
#   --only A,B only the units whose source ends in one of these (the same)
# OUT gets: section.json, owned.txt, samples.tsv, migrate.log, migrate.time,
# rounds/, store/, summary.json, result.txt, counts.txt.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ "$#" -ge 4 ] || { sed -n '2,25p' "${BASH_SOURCE[0]}" >&2; exit 2; }
ROOT="$(realpath "$1")"; OUT="$(realpath -m "$2")"; S="$(realpath "$3")"; ERR="$4"; shift 4
[ "$ERR" = - ] || ERR="$(realpath "$ERR")"
STOP=0 N=0 ONLY= ADDED=
while [ "$#" -gt 0 ]; do
  case "$1" in
    --stop-after) STOP="$2"; shift 2 ;;
    --spread) N="$2"; shift 2 ;;
    --only) ONLY="$2"; shift 2 ;;
    --added) ADDED="$(realpath "$2")"; shift 2 ;;
    *) echo "run.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
declare -F tm_build >/dev/null || { echo "run.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "run.sh: $OUT exists: give a new directory" >&2; exit 2; }
mkdir -p "$OUT"
cd "$OUT"
top="$(git -C "$here" rev-parse --show-toplevel)"
git -C "$top" archive "${WIDE_KIT_REF:-origin/probes/onboarding}" onboarding | tar x -C "$OUT"
git -C "$top" rev-parse "${WIDE_KIT_REF:-origin/probes/onboarding}" > kit-commit.txt
K="$OUT/onboarding"
python3 -I "$here/../all/join.py" "$ROOT" "$OUT" $([ "$ERR" = - ] || echo "$ERR") | tee result.txt
[ "$N" = 0 ] || python3 -I -c 'import json, sys
n, db = int(sys.argv[1]), json.load(open("section.json"))
json.dump([db[i * len(db) // n] for i in range(n)], open("section.json", "w"), indent=0)' "$N"
[ -z "$ONLY" ] || python3 -I -c 'import json, sys
db = [e for e in json.load(open("section.json")) if e["file"].endswith(tuple(sys.argv[1].split(",")))]
json.dump(db, open("section.json", "w"), indent=0)' "$ONLY"
[ -z "$ADDED" ] || python3 -I -c 'import json, sys
db, more = json.load(open("section.json")), json.load(open(sys.argv[1]))
json.dump(db + more, open("section.json", "w"), indent=0)
print("added units: %d, units in all: %d" % (len(more), len(db) + len(more)))' "$ADDED" | tee -a result.txt
ownership=()
while read -r d; do
  ownership+=(--owned "$d")
  [ ! -d "$d" ] || ownership+=(--unobserved "$d")
done < owned.txt
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
cp "$here/steps" steps
echo "start $(date -u +%H:%M:%S) UTC, $(date +%s)" | tee -a result.txt
python3 -I "$here/../watch.py" "$S" "$OUT/store" samples.tsv coordinator.pid "$STOP" 10 &
watcher=$!
python3 -I "$here/../seventh/who.py" "$OUT/store" who.tsv coordinator.pid &
who=$!
rc=0
tm_build /usr/bin/time -v -o migrate.time "$S" migrate run --db section.json --from clang --to llvm \
  --placement-assumptions --judged-control --judge-rounds 3 \
  --outcome-digest only \
  --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --steps "$OUT/steps" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" --memory 88G > migrate.log 2>&1 || rc=$?
echo "exit $rc; end $(date -u +%H:%M:%S) UTC, $(date +%s)" | tee -a result.txt
wait "$watcher" "$who" || true
args=()
[ ! -s summary.json ] || args+=(--summary summary.json)
[ ! -s rounds/conflicts.json ] || args+=(--conflicts rounds/conflicts.json)
[ ! -s rounds/run-times.json ] || args+=(--run-times rounds/run-times.json)
: > counts.txt
[ "${#args[@]}" -eq 0 ] || python3 -I "$K/counts.py" "${args[@]}" > counts.txt || true
echo "OUT: $(du -sm "$OUT" | cut -f1) MiB" | tee -a result.txt
