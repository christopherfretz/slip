#!/bin/bash
# slice.sh <label> <commit> <mode>...: one library slice per mode at a commit, in the worktree $SLIP_WORK/wt/slice (made when missing).
#   ord  ordinary       lad  ladders       jud  judged engine        (lib/Support, 157 units, closed world, C++17)
#   ...23  the database at C++23 (setup/corpus23.sh first)      ...ir  lib/IR in place of lib/Support
# 30 to 60 minutes per mode. Slices take turns on one lock. Results: $SLIP_WORK/results/<label>-<mode>.out: the `target=` line, the kept
# directory (final.patch, summary.json, verify-report.json) and the patch's sha256. e3b0c442... is the hash of an EMPTY patch.
set -u; . "$(dirname "${BASH_SOURCE[0]}")/../env.sh"; T=$SLIP_TOOLS/setup
l=$1 h=$2; shift 2; W=$SLIP_WORK/wt/slice R=$SLIP_WORK/results; export CARGO_TARGET_DIR=$SLIP_WORK/target/slice
exec 5>"$SLIP_WORK/locks/slice"; flock 5
[ -d "$W" ] || git -C "$SLIP_TOOLS" worktree add -q --detach "$W" "$h" || exit 1
cd "$W" || exit 1; git checkout -q --detach "$h" && git submodule update -q --init kiln || exit 1
state() { git rev-parse HEAD; git status --porcelain --untracked-files=no; }
[ "$(state | wc -l)" = 1 ] || { echo "refused: $W has tracked edits"; exit 1; }
bash "$T/heavy.sh" cargo build --release -p slip_cli -p xtask > "$R/$l-build.log" 2>&1 || { echo "build failed"; tail -5 "$R/$l-build.log"; exit 1; }
built=$(state)
for m in "$@"; do
  C=$SLIP_CORPUS_DIR; case $m in *23*) C=${SLIP_CORPUS_DIR%/}23;; esac
  case $m in lad*) f="--site-ladders --judge-rounds 10";; jud*) f="--judged-control";; ord*) f=;; *) echo "unknown mode $m"; exit 2;; esac
  g=lib-support-slice; case $m in *ir) g=lib-ir-slice;; esac
  { echo "=== $l-$m $h kiln $(git -C kiln rev-parse --short HEAD) $(date +%T)"
    SLIP_CORPUS_DIR=$C cargo xtask corpus target run $g --keep --verify-timeout 3600 $f > "$R/$l-$m.log" 2>&1; echo "=== exit $? $(date +%T)"
    tail -4 "$R/$l-$m.log" | cut -c1-1500
    d=$(grep -oE "$C/llvm/migrate/\S+" "$R/$l-$m.log" | tail -n 1); [ -n "$d" ] && sha256sum "$d/final.patch"
    [ "$(state)" = "$built" ] || echo "WARNING: the worktree moved during the slice"; } > "$R/$l-$m.out" 2>&1
  cat "$R/$l-$m.out"
  # The copies of the source tree are about 190,000 files each; patch, report and store are kept elsewhere.
  [ -d "$CARGO_TARGET_DIR/corpus-targets" ] && find "$CARGO_TARGET_DIR/corpus-targets" -mindepth 1 -delete
done
