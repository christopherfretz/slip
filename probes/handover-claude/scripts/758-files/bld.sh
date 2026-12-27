#!/bin/bash
# bld.sh <n>: build the hook binary into $BUILD/758-scratch/slip-hook<n>
. $ENV_FILE; cd $BUILD/wt/758
CARGO_TARGET_DIR=$BUILD/target/758 bash $BUILD/heavy.sh cargo test -p slip_cli --test wp758_lost_reader --no-run > $BUILD/758-scratch/bld.log 2>&1; rc=$?
tail -5 $BUILD/758-scratch/bld.log; [ $rc = 0 ] || exit $rc
cp "$(grep -oE '$BUILD/target/758/debug/deps/wp758_lost_reader-[0-9a-f]+' $BUILD/758-scratch/bld.log | tail -1)" $BUILD/758-scratch/slip-hook$1; echo $BUILD/758-scratch/slip-hook$1 > $BUILD/758-scratch/slip.path
