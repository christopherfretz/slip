. $ENV_FILE; unset MAKEFLAGS JOBSERVER_FIFO SLIP_JOBSERVER_FIFO
cd $BUILD/622-scratch/r4; T=$NOTES/622-files/count-c-linkage.py; DB=$BUILD/corpus/llvm$BUILD/compile_commands.json
count() { n=$1; shift; mv -f homes.lines homes.prev 2>/dev/null; python3 $T ./slip-count $DB llvm $BUILD/622-scratch/r4/cc-$n "$@" > cc-$n.out; mv homes.lines homes-$n.lines; echo "== $n"; head -5 cc-$n.out; echo lines $(wc -l < homes-$n.lines); echo "not global only:"; awk -F'\t' '{s=$1; gsub(/\*/,"",s); if (s!="::") print}' homes-$n.lines | sort | uniq -c | head -20; echo "owned definitions, global only:" $(awk -F'\t' '$1=="::*"{print $2"\t"$3}' homes-$n.lines | sort -u | wc -l); }
count slice /llvm/lib/Support/ /llvm/lib/Demangle/
count closure /llvm/lib/BinaryFormat/ /llvm/lib/Bitstream/ /llvm/lib/Demangle/ /llvm/lib/IR/ /llvm/lib/Remarks/ /llvm/lib/Support/ /llvm/lib/TableGen/ /llvm/lib/TargetParser/ /llvm/lib/Testing/Support/ /llvm/utils/TableGen/ /llvm/unittests/Support/ /third-party/unittest/
echo CCDONE
