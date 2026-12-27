while pgrep -f "python3 vals.py" >/dev/null; do sleep 5; done
cd $NOTES/622-files; export GCC13=1
nice -n 10 python3 p622.py -b $BUILD/622-scratch/slip-n1 -m judged,ladders,ordinary -j 6 -t m2 -s 23 > $BUILD/622-scratch/m2.txt 2>&1
