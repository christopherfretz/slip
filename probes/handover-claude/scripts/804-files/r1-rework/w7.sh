#!/bin/bash
# w7.sh <filter...>: migrate_run of the 713 tree
. $BUILD/765-scratch/env713.sh; cargo fmt -p slip_cli; O=${OUT:-$BUILD/765-scratch/f1/m.out}
bash $BUILD/heavy-first.sh cargo test -p slip_cli --test migrate_run --no-run > $BUILD/765-scratch/f1/cm.out 2>&1; grep -A9 "^error\|^warning" $BUILD/765-scratch/f1/cm.out | head -60
B=$(grep -o '$BUILD/target[^)]*' $BUILD/765-scratch/f1/cm.out | tail -1); [ -n "$B" ] || exit 1; cd crates/slip_cli
env -u MAKEFLAGS -u CARGO_MAKEFLAGS -u JOBSERVER_FIFO nice -n 10 $B "$@" --test-threads 6 > $O 2>&1
grep "^test " $O; grep "panicked at" -A5 $O | cut -c1-1200
