#!/usr/bin/env bash
# pass.sh ROOT SECTION N OUT SLIP [--perf] [--digest off|first|only] [--from NS] [--to NS]
#         [--own PATH]... [--main-prefix PATH] [--units FILE] [--stop-after-plan]
#
# One judged pass over the first N units of SECTION, as wide/run-section.sh
# runs it, without the survey before it, with a memory sample every 5 s.
#   --perf            profiles one worker at a time (watch.py)
#   --digest V        the value of --outcome-digest (default only)
#   --from, --to      other namespaces than the section's
#   --own PATH        (below ROOT) owned INSTEAD of the section's paths
#   --main-prefix P   only units whose source lies below ROOT/P count for N
#   --units FILE      the units whose sources FILE lists (below ROOT)
#   --stop-after-plan interrupts the run when the first plan step is recorded
# OUT gets: section.json, samples.tsv, migrate.log, migrate.time, summary.json,
# rounds/, store/, final.patch, phases.tsv, result.txt.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
[ "$#" -ge 5 ] || { sed -n '2,18p' "${BASH_SOURCE[0]}" >&2; exit 2; }
ROOT="$(realpath "$1")"; NAME="$2"; N="$3"; OUT="$(realpath -m "$4")"; S="$(realpath "$5")"; shift 5
PERF=- DIGEST=only FROM= TO= PREFIX= UNITS_FILE= STOP=
OWN=()
while [ "$#" -gt 0 ]; do
  case "$1" in
    --perf) PERF="$OUT/perf"; shift ;;
    --digest) DIGEST="$2"; shift 2 ;;
    --from) FROM="$2"; shift 2 ;;
    --to) TO="$2"; shift 2 ;;
    --own) OWN+=("$2"); shift 2 ;;
    --main-prefix) PREFIX="$2"; shift 2 ;;
    --units) UNITS_FILE="$(realpath "$2")"; shift 2 ;;
    --stop-after-plan) STOP=--stop-after-plan; shift ;;
    *) echo "pass.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
declare -F tm_build >/dev/null || { echo "pass.sh: source the recipe env.sh first" >&2; exit 2; }
[ ! -e "$OUT" ] || { echo "pass.sh: $OUT exists: give a new directory" >&2; exit 2; }
mkdir -p "$OUT"
[ "$PERF" = - ] || mkdir "$PERF"
cd "$OUT"
python3 -I - "$ROOT" "$NAME" "$N" "$PREFIX" "$UNITS_FILE" "${OWN[@]}" <<'P'
import json, os, sys
root, name, n, prefix, units = sys.argv[1:6]
s = {x['name']: x for x in json.load(open(root + '/wide/sections/sections.json'))}[name]
db = json.load(open(root + '/wide/sections/' + s['database']))
path = lambda e: os.path.normpath(os.path.join(e['directory'], e['file']))  # noqa: E731
db = [e for e in db if path(e).startswith(root + '/' + prefix)]
if units:
    names = [root + '/' + x for x in open(units).read().split()]
    db = sorted((e for e in db if path(e) in names), key=lambda e: names.index(path(e)))
db = db[:int(n)]
json.dump(db, open('section.json', 'w'), indent=0)
open('section.env', 'w').write('OLD=%s\nNEW=%s\nUNITS=%d\n' % (s['from'], s['to'], len(db)))
with open('owned.txt', 'w') as f:
    for d in sys.argv[6:] or s['owned']:
        f.write('%s/%s\n' % (root, d))
P
. ./section.env
FROM="${FROM:-$OLD}" TO="${TO:-$NEW}"
ownership=()
while read -r d; do
  ownership+=(--owned "$d")
  [ ! -d "$d" ] || ownership+=(--unobserved "$d")
done < owned.txt
echo "$NAME, $UNITS units, $FROM -> $TO, digest $DIGEST, owned paths $(wc -l < owned.txt)" | tee result.txt
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
: > steps
python3 -I "$here/watch.py" "$S" "$OUT/store" samples.tsv "$PERF" 5 $STOP &
watcher=$!
rc=0
tm_build /usr/bin/time -v -o migrate.time "$S" migrate run --db section.json --from "$FROM" --to "$TO" \
  --closed-world --placement-assumptions --judged-control --max-rounds 12 \
  --outcome-digest "$DIGEST" \
  --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --steps "$OUT/steps" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" --memory 9G > migrate.log 2>&1 || rc=$?
echo "exit $rc" | tee -a result.txt
wait "$watcher" || true
python3 -I "$here/phases.py" "$S" "$OUT/store" | tee phases.tsv
