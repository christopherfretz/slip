#!/bin/bash
# t.sh <filters...>: compile the lib tests and run them
cd $BUILD/wt/713; . $BUILD/765-scratch/env713.sh; cargo fmt -p slip_cli; bash $BUILD/heavy-first.sh cargo test -p slip_cli --lib --no-run > $BUILD/765-scratch/c7l.out 2>&1; grep -A9 "^error\|^warning" $BUILD/765-scratch/c7l.out | head -90; B=$(grep -o '$BUILD/target[^)]*' $BUILD/765-scratch/c7l.out | tail -1); [ -n "$B" ] && for f in "$@"; do MAKEFLAGS= $B $f --test-threads 4 2>&1 | grep -v "ok$" | cut -c1-900| tail -110; done
