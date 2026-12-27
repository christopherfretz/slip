#!/bin/bash
# run13.sh <binary> <label> <corpus root> <db>: `slip migrate run`, engine, plain shape, lib-support-slice's sides; same arguments as the corpus runner; SIGTERM after 45 min
. $ENV_FILE; b=$1 l=$2 R=$3 db=$4; D=$BUILD/755-scratch/r13/$l; T=$BUILD/755-scratch/t.done; S=$R/llvm/src/llvm
[ -e "$D" ] && { echo "$l exists" >> $T; exit 1; }; mkdir -p $D
while [ -e $BUILD/locks/drain ]; do sleep 5; done
O=(); for p in include/llvm/{ADT,Config,Demangle,Support} lib/Demangle lib/Support; do O+=(--owned $S/$p); done
for p in BLAKE3 rpmalloc; do O+=(--readonly $S/lib/Support/$p); done; for p in Windows BLAKE3 rpmalloc; do O+=(--unobserved $S/lib/Support/$p); done
for f in ARMAttributeParser CodeGenCoverage ELFAttributeParser ScopedPrinter; do O+=(--unobserved $S/lib/Support/$f.cpp); done
echo "$l start $(basename $b) $(date +%T)" >> $T; s=$SECONDS
SLIP_HARNESS=1 $b migrate run --db $db --from llvm --to mason --store $D/store --max-rounds 8 --patch $D/final.patch --vfs $D/vfs.json --declared $D/declared.decl --rounds-dir $D/rounds --summary $D/summary.json --relative-to $R/llvm/src --closed-world --placement-assumptions "${O[@]}" --rebuilt $R/llvm$BUILD --only llvm/lib/Support/ --only llvm/lib/Demangle/ --judged-control --judge-rounds 40 > $D/out.log 2>&1 & p=$!
(while kill -0 $p 2>/dev/null; do [ $((SECONDS-s)) -ge 2700 ] && { kill -TERM $p; echo "$l LIMIT 45min $(date +%T)" >> $T; break; }; sleep 5; done) &
wait $p; echo "$l exit $? $((SECONDS-s))s $(date +%T)" >> $T
