#!/bin/bash
# run.sh <abs slip> <label> "<mode flags>" <policy>: the 200-command set, inputs copied from job 76 (read only there)
S=$1; L=$2; M=$3; P=$4; W=$BUILD/604-scratch/real/w-$L; mkdir -p $W/rounds; cd $W || exit 1
cp $BUILD/job76/real/w-C4/compile_commands.json $BUILD/job76/real/w-C4/owned .
SLIP_HARNESS=1 /usr/bin/time -v $S migrate run --from llvm --to mason -j 12 --rounds-dir rounds $M --closed-world --placement-assumptions --policy $P --db compile_commands.json $(cat owned) --store store --summary s.json --relative-to $BUILD/corpus/llvm --patch p --vfs v.json > out.txt 2> err.txt; echo "exit $?" > done
