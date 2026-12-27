#!/bin/bash
cd $BUILD/briefs/574-probes; C="$(cd cases; ls -d d8* d9*)"
bash all.sh $PWD/tmp/slip-main $PWD/d-main $PWD/d-main.log $C
for m in SKIP NOKEEP COLTIE; do SLIP_MUT=$m bash all.sh $PWD/tmp/slip-mut $PWD/d-$m $PWD/d-$m.log $C; done
MIGRATE_OPTS="--site-ladders --judge-rounds 10" bash all.sh $PWD/tmp/slip-main $PWD/dl-main $PWD/dl-main.log $C
for m in SKIP COLTIE; do SLIP_MUT=$m MIGRATE_OPTS="--site-ladders --judge-rounds 10" bash all.sh $PWD/tmp/slip-mut $PWD/dl-$m $PWD/dl-$m.log $C; done
