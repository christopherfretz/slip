until ! kill -0 $1 2>/dev/null; do sleep 5; done
cd $BUILD/619-scratch/a; export J=6 STD=c++20,c++23
python3 sm.py U-uses main,j,r3n,r2n,r24n ver,lad uses; python3 sm.py U-forms main,j,r3n,r2n,r24n ver forms; echo USES DONE
D=$BUILD/674-scratch/d23; C=$BUILD/corpus; O=$BUILD/619-scratch/real; mkdir -p $O; src=$C/llvm/src/llvm
unset MAKEFLAGS JOBSERVER_FIFO SLIP_JOBSERVER_FIFO; export SLIP_HARNESS=1
OWN="--owned $src/include/llvm/ADT --owned $src/include/llvm/Config --owned $src/include/llvm/Demangle --owned $src/include/llvm/Support --owned $src/lib/Demangle --owned $src/lib/Support --readonly $src/lib/Support/BLAKE3 --readonly $src/lib/Support/rpmalloc --rebuilt $C/llvm$BUILD"
ov=$(ls $D/verify-store/overlays | head -1 | sed s/.ovly//)
for t in j r2n r3n; do S=$BUILD/619-scratch/a/slip-$t; s=$O/$t.st; mkdir $s; for x in VERSION blobs declared overlays; do cp -a $D/verify-store/$x $s/; done
nice -n 10 $S parse --store $s --db $D/compile_commands.json $OWN --only llvm/lib/Support/ --only llvm/lib/Demangle/ -j 6 > $O/$t.map.log 2>&1; echo "$t map $?"
p=$(grep -oE '^plan [0-9a-f]+' $O/$t.map.log | head -1 | cut -d' ' -f2)
nice -n 10 $S verify --plan $p --store $s --declared $D/declared.decl --overlay $ov --findings 100000 --locate 16 --report $O/$t.report.json --round 1 -j 6 > $O/$t.verify.log 2>&1; echo "$t verify $? $(grep -E '^verdict' $O/$t.verify.log)"
find $s -delete; done; echo REAL DONE
