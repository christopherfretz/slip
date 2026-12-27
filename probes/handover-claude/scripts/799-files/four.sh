# four.sh <slip> <tag> [extra...]: the four readers whose texts change
cd $BUILD/799t-scratch; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1 SLIP_MUT_ADL=none
C=$BUILD/corpus/llvm; b=$1; o=$BUILD/799t-scratch/$2; shift 2; mkdir -p $o; export SLIP_TRIAL_ROWS=$o/rows
/usr/bin/time -v $b migrate run --db $BUILD/799t-scratch/four.json --from clang --to llvm $(cat $BUILD/799t-scratch/four.owned) --readonly $C/src/llvm --readonly $C$BUILD/include --store $o/st -j 8 --patch $o/p --summary $o/q.json --rounds-dir $o/rounds --relative-to $C --judged-control --judge-rounds 40 --max-rounds 12 --placement-assumptions --closed-world "$@" > $o/out 2> $o/err; echo "$(basename $o) rc $? $(date +%T)" >> done
