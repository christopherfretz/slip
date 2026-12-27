cd $BUILD/601-scratch/c; export HOLD=0.3 SEC=40
for r in 1 2; do python3 contend.py ../slip-before before; python3 contend.py ../slip-after after; done
