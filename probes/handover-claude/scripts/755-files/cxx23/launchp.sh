#!/bin/bash
# waits for the front-end pass on the patched tree; starts tool C's closure run only if all 398 units were read without an error
. $ENV_FILE; cd $BUILD/755-scratch
until grep -q "parse patched closure rc" t.done; do sleep 1; done
python3 parsebadp.py > parsebadp.txt
[ "$(tail -n 1 parsebadp.txt)" = "398 {'ok': 398}" ] || { echo "launchp: rejected units, not started $(date +%T)" >> t.done; exit 1; }
CROOT=$BUILD/corpus13gp exec bash runclos.sh $BUILD/755-scratch/slip-c-a893a508f4 755-C-closure-gnu23-w22-p $BUILD/755-scratch/db13gp-closure-all.json
