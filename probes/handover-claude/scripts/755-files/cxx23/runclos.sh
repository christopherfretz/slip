#!/bin/bash
# runclos.sh <binary> <label> <db> [<unobserved .cpp, relative to the source root>...]: `slip migrate run` on the `support` closure at gnu++23; sides, generated files and arguments of
# bench/targets.toml [support] as the corpus runner passes them; engine, 40 judge rounds, closed world, placement assumptions, max 12 rounds; SIGTERM after 3 h
. $ENV_FILE; b=$1 l=$2 db=$3; shift 3; R=${CROOT:-$BUILD/corpus13g}/llvm; D=$BUILD/755-scratch/r13/$l; T=$BUILD/755-scratch/t.done
[ -e "$D" ] && { echo "$l exists" >> $T; exit 1; }; mkdir -p $D
while [ -e $BUILD/locks/drain ]; do sleep 5; done
mapfile -t O < <(python3 - "$R" <<'P'
import tomllib,sys
t=tomllib.load(open('$BUILD/wt/755k/bench/targets.toml','rb'))['support']
for k,f in(('owned','--owned'),('generated','--owned'),('readonly','--readonly'),('rebuilt','--rebuilt'),('unobserved','--unobserved')):
    for p in t[k]: print(f); print(sys.argv[1]+'/'+p)
P
); for f in "$@"; do O+=(--unobserved $R/$f); done
printf '%s\n' "${O[@]}" > $D/sides.txt
echo "$l start $(basename $b) $(date +%T)" >> $T; s=$SECONDS
SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 $b migrate run --db $db --from llvm --to mason --store $D/store --max-rounds 12 --patch $D/final.patch --vfs $D/vfs.json --declared $D/declared.decl --rounds-dir $D/rounds --summary $D/summary.json --relative-to $R --closed-world --placement-assumptions "${O[@]}" --judged-control --judge-rounds 40 > $D/out.log 2>&1 & p=$!
(while kill -0 $p 2>/dev/null; do [ $((SECONDS-s)) -ge 10800 ] && { kill -TERM $p; echo "$l LIMIT 3h $(date +%T)" >> $T; break; }; sleep 5; done) &
wait $p; echo "$l exit $? $((SECONDS-s))s $(date +%T)" >> $T
