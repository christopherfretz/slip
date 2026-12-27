cd $NOTES/622-files; export CASES625=1 GCC13=1
nice -n 10 python3 -B p622.py -b $BUILD/622-scratch/slip-622e -t e622 -s 20,23 -m judged -j 6
nice -n 10 python3 -B p622.py -b $BUILD/622-scratch/slip-b426 -t b426 -s 20,23 -m ordinary,ladders -j 6
echo END; date
