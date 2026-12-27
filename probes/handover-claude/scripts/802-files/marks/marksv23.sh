# marksv23.sh <binary> <tag> <workers>: every unit's lookups of the C++23 closure (409 commands), no judging
set -u; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1; R=$BUILD/corpus13gp/llvm; O=$BUILD/802-scratch/ends/marks-$2; mkdir -p $O
mapfile -t A < $BUILD/713c-scratch/r/713c-closure3b/sides.txt; k=(); i=0
while [ $i -lt ${#A[@]} ]; do a=${A[$i]}; [ "$a" = --compiler ] && break; case $a in --owned|--readonly|--rebuilt) k+=("$a" "${A[$((i+1))]}"); i=$((i+2));; --unobserved) i=$((i+2));; *) i=$((i+1));; esac; done
$1 migrate survey --db $BUILD/755-scratch/db13gp-closure-all.json --from llvm --to mason "${k[@]}" --store $O/st -j $3 --format json --relative-to $R > $O/o.json 2> $O/err
echo "rc $? $(date +%T)" > $O/rc
