#!/bin/bash
# modules.sh: the rest of the side-by-side run, one module per turn at the test slot; `touch stop` ends it after the module that runs
# order.py writes todo/<nn>.<module> (names of tests); logs in mod/
S=$BUILD/713t-scratch; mkdir -p $S/mod
for t in $S/todo/*; do
  [ -e $S/stop ] && { echo "stopped before $(basename $t)"; exit; }
  m=$(basename $t); [ -s $S/mod/$m.log ] && continue
  T=4 D=$BUILD/wt/713t/crates/slip_cli bash $BUILD/696-scratch/slot.sh $S/mod/$m.log $S/migrate_run.w --exact $(cat $t)
  echo "$(date +%H:%M) $m $(grep '^test result' $S/mod/$m.log | cut -c1-70)"
done; echo all done
