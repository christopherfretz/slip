# r.sh <binary> <db name> <tag>
cd $BUILD/788-scratch/real; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1
C=$BUILD/corpus/llvm; o=$2-$3; mkdir -p $o
/usr/bin/time -v $1 migrate run --db $2.json --from clang --to llvm $(cat $2.owned) --readonly $C/src/llvm --readonly $C$BUILD/include --store $o/st -j 4 --patch $o/p --summary $o/q.json --relative-to $C --judged-control --judge-rounds 40 --closed-world > $o/out 2> $o/err; echo "$o rc $? $(date +%T)" >> done
