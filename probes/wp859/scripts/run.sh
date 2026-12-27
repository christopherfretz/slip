#!/usr/bin/env bash
# run.sh NAME [more options of the tool]   (inside a shell that sourced env.sh)
set -u
name=$1; shift
S=$RECIPE_WORK/standin
TREE=root; export ROOT=$S/$TREE WORK=$S/work OUT=$S/out/$name
[ ! -e "$OUT" ] || { echo "exists: $OUT"; exit 2; }
mkdir -p "$OUT"
export SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none SLIP_TRIAL_REACH_HOLDS=1 SLIP_TRIAL_FRIEND_LINES=1
unset SLIP_TRIAL_ROWS SLIP_TRIAL_ENGINE
mapfile -t OWNED < <(python3 -I -c '
import json, os, sys
m = json.load(open(sys.argv[1])); r = m["root"]
for rel in m["owned_src_clang"] + m["owned_build_clang"]:
    print("--owned"); print(os.path.join(r, rel))' "$WORK/closure-meta.json")
echo "owned args ${#OWNED[@]}; reach holds=$SLIP_TRIAL_REACH_HOLDS; friend lines=$SLIP_TRIAL_FRIEND_LINES; rows=${SLIP_TRIAL_ROWS-unset}; engine=${SLIP_TRIAL_ENGINE-unset}; extra=$*" > "$OUT/how.txt"
date -u +%s > "$OUT/start"
cat /sys/fs/cgroup/cpu.stat > "$OUT/cpu.before"
/usr/bin/time -v "$S/bin/slip" migrate run --db "$WORK/compile_commands.json" \
  --from clang --to llvm --closed-world --placement-assumptions --judged-control \
  --judge-rounds 40 --max-rounds 12 --policy "$WORK/moves-preprocessed-entity.policy" \
  --relative-to "$ROOT" "${OWNED[@]}" --readonly "$ROOT/src/llvm" \
  --readonly "$ROOT/src/third-party" --readonly "$ROOT/build" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" \
  --declared "$OUT/declared" --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" \
  "$@" > "$OUT/migrate.log" 2>&1
rc=$?
cat /sys/fs/cgroup/cpu.stat > "$OUT/cpu.after"
date -u +%s > "$OUT/end"
echo $rc > "$OUT/rc"
echo "run $name rc=$rc"
