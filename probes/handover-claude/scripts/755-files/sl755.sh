#!/bin/bash
# sl755.sh <tree/target> <label>: one engine lib/Support slice with the runner's flags on $BUILD/corpus755; ordered beside the lane, so no slice lock
while [ -e $BUILD/locks/drain ]; do sleep 5; done
. $ENV_FILE; export SLIP_CORPUS_DIR=$BUILD/corpus755 CARGO_TARGET_DIR=$BUILD/target/$1; w=$1 l=$2; cd $BUILD/wt/$w || exit 1
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "$l tracked edits" >> $BUILD/755-scratch/t.done; exit 1; }
bash $BUILD/heavy.sh cargo build --release -p slip_cli -p xtask > $BUILD/results/$l-build.log 2>&1 || { echo "$l build failed" >> $BUILD/755-scratch/t.done; exit 1; }
[ "$3" = build ] && { echo "$l built $(git rev-parse HEAD) $(date +%T)" >> $BUILD/755-scratch/t.done; exit 0; }
echo "$l start $(git rev-parse HEAD) $(date +%T)" >> $BUILD/755-scratch/t.done
cargo xtask corpus target run lib-support-slice --judged-control --judge-rounds 40 --keep --verify-timeout 3600 > $BUILD/results/$l.log 2>&1; r=$?
echo "$l exit $r $(date +%T)" >> $BUILD/755-scratch/t.done
[ -d "$CARGO_TARGET_DIR/corpus-targets" ] && find "$CARGO_TARGET_DIR/corpus-targets" -mindepth 1 -delete
