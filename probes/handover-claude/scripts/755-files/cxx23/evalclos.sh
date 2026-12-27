#!/bin/bash
# evalclos.sh: image tree now; when tool C's closure run has ended with a patch: patch it, unit names. The comparison itself is cmpclos.sh.
. $ENV_FILE; W=$BUILD/755-scratch; D=$W/r13/755-C-closure-gnu23-w22-p; C=$W/cmpclos; T=$W/t.done; DB=$W/db13gp-closure-all.json
mkdir -p $C/image; nice -n 10 cp -a $BUILD/corpus13gp/llvm/src $BUILD/corpus13gp/llvm$BUILD $C/image/; echo "evalclos image copy rc $? $(date +%T)" >> $T
until grep -q "755-C-closure-gnu23-w22-p exit" $T; do sleep 2; done
[ -s $D/final.patch ] || { echo "evalclos no patch $(date +%T)" >> $T; exit 1; }
(cd $C/image && patch -s -p0 < $D/final.patch); echo "evalclos patch rc $? files $(grep -c '^+++ ' $D/final.patch) rej $(find $C/image -name '*.rej' | wc -l) $(date +%T)" >> $T
P=$(python3 -c "import json;print(json.load(open('$D/summary.json'))['plan'])")
bash $C/units.sh $W/slip-c-a893a508f4 $P $D/store $DB > $C/units.txt 2> $C/units.err; echo "evalclos units rc $? $(wc -l < $C/units.txt) $(date +%T)" >> $T
