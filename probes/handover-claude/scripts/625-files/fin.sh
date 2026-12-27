# the whole program set on the final binaries: this branch, and its merge with wip/622e for the engine
cd $NOTES/622-files; export CASES625=1 GCC13=1
cp $BUILD/target/625/debug/slip $BUILD/625-scratch/slip-final
nice -n 10 python3 -B p622.py -b $BUILD/625-scratch/slip-final -t fin -s 20,23 -m ordinary,ladders -j 6
echo END1; date
nice -n 10 python3 -B p622.py -b $BUILD/target/625t/debug/slip -t fin-j -s 20,23 -m judged -j 6
echo END2; date
