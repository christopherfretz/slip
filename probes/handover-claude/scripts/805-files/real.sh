# real.sh BIN DB OWNED TAG JUDGE [extra]: clang into llvm, engine, real files
unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1; cd $BUILD/hdr-scratch/dir
C=$BUILD/corpus/llvm; b=$1; db=$2; ow=$3; o=$BUILD/hdr-scratch/dir/R/$4; j=$5; shift 5; mkdir -p $o; export SLIP_DIR_LOG=$o/dirs
/usr/bin/time -v nice $b migrate run --db $db --from clang --to llvm $(cat $ow) --readonly $C/src/llvm --readonly $C$BUILD/include --store $o/st -j 4 --patch $o/p --summary $o/q.json --rounds-dir $o/rounds --relative-to $C --judged-control --judge-rounds $j --placement-assumptions --closed-world "$@" > $o/out 2> $o/err; echo "$(basename $o) rc $? $(date +%T)" >> done
