#!/bin/bash
# inv21.sh <slip> <dir>: the 21-file set, engine
. $ENV_FILE; cd $2
SLIP_HARNESS=1 /usr/bin/time -v $1 migrate run --from llvm --to mason -j 12 --rounds-dir rounds --closed-world --placement-assumptions --judged-control --judge-rounds ${JR:-40} --db compile_commands.json $(cat owned) --store store --summary s.json --relative-to $BUILD/corpus/llvm --patch p --vfs v.json > out.txt 2> err.txt; echo "exit $?" > exit
