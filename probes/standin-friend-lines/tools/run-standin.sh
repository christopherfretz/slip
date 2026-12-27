#!/usr/bin/env bash
# run-standin.sh NAME TOOL_WORKTREE [STOP_AFTER_JUDGMENT] [MAX_SECONDS]
# The command of standin.md section 2.2, -j 4 (12 GiB container), fresh store.
set -euo pipefail
source WORKSPACE/project-recipe/env.sh
name=$1 tool=$2 stop=${3:-0} max=${4:-0}
export ROOT=$RECIPE_WORK/standin/tree WORK=$RECIPE_WORK/standin/work OUT=$RECIPE_WORK/standin/$name
[ ! -e "$OUT" ] || { echo "exists: $OUT"; exit 1; }
mkdir -p "$OUT"
cd "$tool"; SLIP_BIN=$RECIPE_WORK/standin/slip-bin
{ echo "tool $(git rev-parse HEAD) kiln $(git -C kiln rev-parse HEAD) dirty=$(git status --porcelain --untracked-files=no | wc -l)"; "$SLIP_BIN" --version; sha256sum "$SLIP_BIN" | cut -c1-64; } > "$OUT/tool.txt"
export SLIP_TRIAL_FRIEND_LINES=1 SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none
mapfile -t OWNED_FLAGS < <(python3 -c '
import json, os, sys
m = json.load(open(sys.argv[1])); r = m["root"]
for rel in m["owned_src_clang"] + m["owned_build_clang"]:
    print("--owned"); print(os.path.join(r, rel))' "$WORK/closure-meta.json")
date -u +%FT%TZ > "$OUT/start"; t0=$(date +%s)
tm_build /usr/bin/time -v -o "$OUT/time.txt" sh -c 'echo $$ > "$0"; exec "$@"' "$OUT/pid" "$SLIP_BIN" migrate run -j 4 \
  --db "$WORK/compile_commands.json" --from clang --to llvm --closed-world --placement-assumptions \
  --judged-control --judge-rounds 40 --max-rounds 12 --policy "$WORK/moves-preprocessed-entity.policy" \
  --relative-to "$ROOT" "${OWNED_FLAGS[@]}" --readonly "$ROOT/src/llvm" --readonly "$ROOT/src/third-party" \
  --readonly "$ROOT/build" --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" \
  --declared "$OUT/declared" --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" > "$OUT/migrate.log" 2>&1 &
job=$!
while [ ! -s "$OUT/pid" ]; do kill -0 $job; sleep 0.2; done
pid=$(cat "$OUT/pid")
python3 "$RECIPE_WORK/standin/sample_memory.py" "$pid" "$OUT/memory.tsv" &
why=ended
while kill -0 "$pid" 2>/dev/null; do
  sleep 5
  now=$(( $(date +%s) - t0 ))
  n=$( { find "$OUT/store/shards" -mindepth 2 -maxdepth 2 -name 'verify.*' 2>/dev/null || true; } | wc -l)
  [ "$n" = "$(cat "$OUT/judgments" 2>/dev/null || echo 0)" ] || { echo "$n" > "$OUT/judgments"; echo -e "$now\t$n" >> "$OUT/judgment-start.tsv"; }
  if [ "$stop" -gt 0 ] && [ "$n" -gt "$stop" ]; then why="stopped after judgment $stop"; break; fi
  if [ "$max" -gt 0 ] && [ "$now" -gt "$max" ]; then why="stopped at $max s"; break; fi
done
if [ "$why" != ended ]; then
  tr '\0' ' ' < /proc/$pid/cmdline | cut -c1-120 > "$OUT/stopped-process"; grep -q 'migrate run' "$OUT/stopped-process"
  kill -TERM "$pid"
fi
rc=0; wait $job || rc=$?
date -u +%FT%TZ > "$OUT/end"
echo "$name: $why, rc=$rc, elapsed=$(( $(date +%s) - t0 )) s" | tee "$OUT/end-reason"
sleep 2; echo "slip processes left: $(ps -eo args | grep -c "^$SLIP_BIN" || true)" | tee -a "$OUT/end-reason"
python3 -c 'import json;d=json.load(open("/run/tm-jobs/status.json"));print("job slots over",d["over"],"lost",d["lost"])' | tee -a "$OUT/end-reason"
grep -E 'Elapsed|User time|System time|Maximum resident' "$OUT/time.txt"
du -sh "$OUT/store"; stat -c 'patch bytes %s' "$OUT/final.patch" 2>/dev/null || echo "no patch file"
tail -c 1500 "$OUT/migrate.log"
