# r104.sh <binary> <tag>: the run (clang -> llvm, 104 units) with its flags
cd $BUILD/788-scratch/real; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1
C=$BUILD/corpus/llvm; o=s104-$2; mkdir -p $o
/usr/bin/time -v $1 migrate run --db s104.json --from clang --to llvm $(cat s104.owned) --readonly $C/src/llvm --readonly $C$BUILD/include --policy s104.policy --store $o/st -j 16 --patch $o/p --summary $o/q.json --relative-to $C --judged-control --judge-rounds 40 --max-rounds 12 --placement-assumptions --closed-world > $o/out 2> $o/err; echo "$o rc $? $(date +%T)" >> done
