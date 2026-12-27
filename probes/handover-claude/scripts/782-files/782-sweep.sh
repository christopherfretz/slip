# final sweep of the merged binary of WP-782 in all modes, all its programs at C++17/20/23
cd $BUILD/hdr-scratch/g730; B=$PWD/slip-782p2
sed -i "s/for s in ('17','23')\]/for s in ('17','20','23')]/" opr4.py
for m in eng lad ord open; do for f in sa opr inj opr2 opr3 opr4; do python3 $f.py run $B f782 $m > f782-$f-$m.txt 2>&1; done; done
echo SWEEP done; grep -c . f782-*.txt; grep -l "WRONG IMAGE\|Traceback" f782-*.txt
