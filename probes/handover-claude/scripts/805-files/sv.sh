# sv.sh DB OWNED TAG J: the plan alone (survey and fold), with the directive and resident logs
unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO SLIP_MUT_RES; export SLIP_HARNESS=1; cd $BUILD/hdr-scratch/dir
C=$BUILD/corpus/llvm; o=$BUILD/hdr-scratch/dir/S/$3; mkdir -p $o; export SLIP_DIR_LOG=$o/dirs SLIP_RES_LOG=$o/res
P=$($BUILD/hdr-scratch/dir/slip-dirx-log plan --closed-world --db $1 --store $o/st 2>&1 | awk "/^plan/{print \$NF; exit}"); /usr/bin/time -v nice $BUILD/hdr-scratch/dir/slip-dirx-log migrate survey --plan $P --from clang --to llvm $(cat $2) --readonly $C/src/llvm --readonly $C$BUILD/include --store $o/st -j $4 --format json --relative-to $C > $o/out 2> $o/err; echo "S-$3 rc $? $(date +%T)" >> done
