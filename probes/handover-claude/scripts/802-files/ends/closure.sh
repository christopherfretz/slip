# closure.sh <slip> <label> [j]: the uncut C++23 / GCC 13 closure (409 commands), judged engine, then the four columns. Work $BUILD/802-scratch/ends/c-<label>; ADL=none sets SLIP_MUT_ADL=none
. $ENV_FILE; s=$1 l=$2 j=${3:-40}; [ "$ADL" = none ] && export SLIP_MUT_ADL=none; R=$BUILD/corpus13gp/llvm; db=${DB:-$BUILD/755-scratch/db13gp-closure-all.json}
D=$BUILD/802-scratch/ends/c-$l; [ -e $D ] && { echo "$D exists"; exit 1; }; mkdir -p $D; unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO
mapfile -t O < $BUILD/713c-scratch/r/713c-closure3b/sides.txt; k=(); for a in "${O[@]}"; do [ "$a" = --compiler ] && break; k+=("$a"); done
if [ $l = port ] && [ ! -e $D/../ff ]; then # first the count of lost certificates on MAIN's image
  M=$BUILD/802-scratch/ends/c-main; CW=--closed-world MAINCOLS=$M/cols.txt bash $BUILD/802-scratch/ends/ff.sh $M $db $BUILD/802-scratch/ends/ff $j "${k[@]}" 2>&1 | tee $BUILD/802-scratch/ends/ff.txt; fi
b=$SECONDS; SLIP_HARNESS=1 timeout -s TERM ${LIMIT:-16200} $s migrate run --db $db --from llvm --to mason --store $D/store --max-rounds 12 --patch $D/patch --vfs $D/vfs.json --declared $D/declared.decl \
  --rounds-dir $D/rounds --summary $D/summary.json --relative-to $R --closed-world --placement-assumptions "${k[@]}" --judged-control --judge-rounds 40 -j $j > $D/out.log 2>&1
echo "closure $l rc $? $((SECONDS-b))s" | tee $D/ends.txt; bash $BUILD/802-scratch/ends/cols.sh $s $D $D/declared.decl $j 2>&1 | tee -a $D/ends.txt
