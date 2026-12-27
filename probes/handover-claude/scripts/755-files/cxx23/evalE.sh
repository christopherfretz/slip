. $ENV_FILE; W=$BUILD/755-scratch; C=$W/cmpclos; D=$W/r13/755-E-closure-gnu23-w22-p; cd $C
[ -e imageE ] || { mkdir imageE; nice cp -a $BUILD/corpus13gp/llvm/src $BUILD/corpus13gp/llvm$BUILD imageE/; echo "imageE copy rc $? $(date +%T)" >> $W/t.done; }
until grep -q "^755-E-closure-gnu23-w22-p exit" $W/t.done; do sleep 1; done
[ -s $D/final.patch ] || { echo "evalE no patch $(date +%T)" >> $W/t.done; exit 1; }
(cd imageE && patch -s -p0 < $D/final.patch) > patchE.log 2>&1; echo "evalE patch rc $? files $(grep -c '^+++ ' $D/final.patch) $(date +%T)" >> $W/t.done
nice -n 5 python3 run3E.py u/units.txt $D/summary.json $C/imageE details-E.json 8 > compare-E.txt 2>&1; r=$?
python3 classify.py details-E.json asm-E $C/imageE/ > classes-E.txt 2>&1; python3 cov2.py $D details-E.json > covered-E.txt 2>&1
echo "compare E rc $r $(date +%T)" >> $W/t.done
