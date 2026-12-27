. $ENV_FILE; A=$BUILD/corpus13g B=$BUILD/corpus13gp; mkdir -p $B/llvm
nice -n 10 cp -a $A/llvm/src $A/llvm$BUILD $B/llvm/ && (cd $B/llvm/src && patch -s -p1 < $NOTES/619c-files/cxx23-llvm19.patch); echo "patched tree rc $? $(date +%T)" >> $BUILD/755-scratch/t.done.p
sed 's#$BUILD/corpus13g/#$BUILD/corpus13gp/#g' $BUILD/755-scratch/db13g-closure-all.json > $BUILD/755-scratch/db13gp-closure-all.json
