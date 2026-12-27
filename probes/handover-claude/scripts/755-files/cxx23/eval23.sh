#!/bin/bash
# eval23.sh: when the tool C slice has ended with a patch: unit names, image tree, g++-13 comparison
. $ENV_FILE; W=$BUILD/755-scratch; D=$W/r13/755-C-gnu23-w22-less4; C=$W/cmp23; T=$W/t.done; DB=$W/db13g-less4.json
until grep -q "755-C-gnu23-w22-less4 exit" $T; do sleep 2; done
[ -s $D/final.patch ] || { echo "eval23 no patch $(date +%T)" >> $T; exit 1; }
(cd $C/image && patch -s -p0 < $D/final.patch); echo "eval23 patch rc $? files $(grep -c '^+++ ' $D/final.patch) rej $(find $C/image -name '*.rej' | wc -l) $(date +%T)" >> $T
P=$(python3 -c "import json;print(json.load(open('$D/summary.json'))['plan'])")
bash $C/units.sh $W/slip-c-a893a508f4 $P $D/store $DB > $C/units.txt 2> $C/units.err; echo "eval23 units rc $? $(wc -l < $C/units.txt) $(date +%T)" >> $T
nice -n 5 python3 $C/compare.py --db $DB --tree $BUILD/corpus13g/llvm/src=$C/image --summary $D/summary.json --units $C/units.txt --cc g++-13 --gcc-install-dir /usr/lib/gcc/x86_64-linux-gnu/13 --flag=-fno-lifetime-dse --jobs 8 --out $C/details.json > $C/compare.txt 2>&1; echo "eval23 compare rc $? $(date +%T)" >> $T
