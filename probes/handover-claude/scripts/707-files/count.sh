#!/bin/bash
# count.sh: PARSE ONLY (slip parse with the counting build), one log per target
. $ENV_FILE; O=$BUILD/707-scratch/count
until grep -q "Finished\|^error" $BUILD/707-scratch$BUILD.log && [ -e $BUILD/707-scratch/slip-count ]; do sleep 5; done; sleep 5
for n in depstays sample support; do
  mapfile -t A < $O/$n.args; [ -e $O/$n.tsv ] && rm -f $O/$n.tsv
  SLIP_HARNESS=1 ZZ707_LOG=$O/$n.tsv nice -n 10 $BUILD/707-scratch/slip-count parse --db $O/$n.json "${A[@]}" --store $O/store-$n -j 8 > $O/$n.out 2>&1; echo "$n rc $? $(grep -c ^TU $O/$n.tsv)"
  find $O/store-$n -mindepth 1 -delete
done
