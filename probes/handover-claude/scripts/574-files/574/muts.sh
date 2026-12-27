#!/bin/bash
cd $BUILD/briefs/574-probes; B=$PWD/tmp/slip-mut
C="$(cd cases; ls -d d* u01* u02* u04* u05-* u05c* u06* u07* u08* u10* u11* u12* u16* u17* u18* u19* u20* p0* p1* p20* p30* p31* p32*)"
for m in SKIP NOKEEP COLTIE; do
  SLIP_MUT=$m bash all.sh $B $PWD/$m-ord $PWD/$m-ord.log $C
  SLIP_MUT=$m MIGRATE_OPTS="--site-ladders --judge-rounds 10" bash all.sh $B $PWD/$m-lad $PWD/$m-lad.log $C
done; echo done
