#!/bin/bash
# cmp3.sh <compare.py> <name>: the g++-13 comparison of tool C's slice image with a given version of the script
. $ENV_FILE; W=$BUILD/755-scratch; D=$W/r13/755-C-gnu23-w22-less4; C=$W/cmp23
echo "cmp $2 sha $(sha256sum $1 | cut -c1-12) start $(date +%T)" >> $W/t.done
nice -n 5 python3 $1 --db $W/db13g-less4.json --tree $BUILD/corpus13g/llvm/src=$C/image --summary $D/summary.json --units $C/units.txt --cc g++-13 --gcc-install-dir /usr/lib/gcc/x86_64-linux-gnu/13 --flag=-fno-lifetime-dse --jobs 8 --out $C/details-$2.json > $C/compare-$2.txt 2>&1; echo "cmp $2 rc $? $(date +%T)" >> $W/t.done
