# marksv.sh <binary> <tag> <workers>: every unit's lookups of the 104-unit run, no judging
set -u; cd $BUILD/788-scratch/real; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1
C=$BUILD/corpus/llvm; O=$BUILD/802-scratch/ends/marks-$2; mkdir -p $O
$1 migrate survey --db s104.json --from clang --to llvm $(cat s104.owned) --readonly $C/src/llvm --readonly $C$BUILD/include --policy s104.policy --store $O/st -j $3 --format json --relative-to $C > $O/o.json 2> $O/err
echo "rc $? $(date +%T)" > $O/rc
