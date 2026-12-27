#!/bin/bash
# cmpclos.sh <compare.py> <name>
. $ENV_FILE; W=$BUILD/755-scratch; D=$W/r13/755-C-closure-gnu23-w22-p; C=$W/cmpclos; R=$BUILD/corpus13gp/llvm
echo "cmpclos $2 sha $(sha256sum $1 | cut -c1-12) start $(date +%T)" >> $W/t.done
nice -n 5 python3 $1 --db $W/db13gp-closure-all.json --tree $R/src=$C/image/src --tree $R$BUILD=$C/image$BUILD --summary $D/summary.json --units $C/units.txt --cc g++-13 --gcc-install-dir /usr/lib/gcc/x86_64-linux-gnu/13 --flag=-fno-lifetime-dse --jobs 8 --out $C/details-$2.json > $C/compare-$2.txt 2>&1; echo "cmpclos $2 rc $? $(date +%T)" >> $W/t.done
