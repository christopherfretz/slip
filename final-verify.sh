#!/bin/bash
# usage: final-verify.sh <work dir of the harness run> <slip binary> <new out dir> <jobs>
# The harness's step 2b (xtask/src/corpus/migrate.rs) on a kept work directory,
# without `slip parse`: the map records in verify-store are used as they are.
set -u
W=$(realpath "$1"); SLIP=$(realpath "$2"); J=$4
mkdir "$3" || exit 9
OUT=$(realpath "$3")
PLAN=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['plan'])" "$W/summary.json")
OVERLAY=$(python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['overlay'])" "$W/summary.json")
ls "$W/verify-store/plans/$PLAN.plan" "$W/verify-store/overlays/$OVERLAY.ovly" "$W/declared.decl" "$W/verify-observers" || exit 9
run() { # round, more arguments
  local r=$1; shift
  SLIP_HARNESS=1 "$SLIP" verify --plan "$PLAN" --store "$W/verify-store" --declared "$W/declared.decl" \
    --overlay "$OVERLAY" --findings 100000 --locate 16 --report "$OUT/report-$r.json" \
    --harness-selection "$W/verify-observers" -j "$J" --round "$r" "$@" > "$OUT/verify-$r.out" 2> "$OUT/verify-$r.err"
  echo "round $r: exit $? (0, 1 and 4 are results)"
}
run 1
python3 "$(dirname "$0")/tiers.py" "$W" "$OUT/report-1.json"; rc=$?
# The harness asks a second, strict round only in this case.
if [ $rc = 3 ]; then run 2 --strict-patterns; python3 "$(dirname "$0")/tiers.py" "$W" "$OUT/report-2.json"; fi
