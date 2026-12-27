# r.sh <binary> <tag>: DiagnosticTest.cpp alone with the 104-unit run's flags, with the units that define what it uses
cd $BUILD/f7/dt; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1
C=$BUILD/corpus/llvm; o=$BUILD/f7/dt/$2; mkdir -p $o
/usr/bin/time -v $1 migrate run --db $BUILD/f7/ds.json --from clang --to llvm $(cat $BUILD/f7/ds.owned) --readonly $C/src/llvm --readonly $C$BUILD/include --store $o/st -j 4 --patch $o/p --summary $o/q.json --rounds-dir $o/rounds --relative-to $C --judged-control --judge-rounds 40 --max-rounds 12 --placement-assumptions --closed-world > $o/out 2> $o/err; echo "$2 rc $? $(date +%T)" >> done
