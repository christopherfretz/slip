#!/bin/bash
# tree = eed908b90e (judged-core-4) + mutant + edit-d.py; after the slip-cw build
until grep -q "^exit" $BUILD/604-scratch$BUILD-cw.log; do sleep 2; done
cp $BUILD/target/604e/release/slip $BUILD/604-scratch/slip-cw
cd $BUILD/wt/604e && git reset -q --hard eed908b90e && git apply --3way $BUILD/604-scratch/probe-engine-AC.patch && python3 $BUILD/604-scratch/edit-d.py && git status --short && cargo build --release -p slip_cli --bin slip && cp $BUILD/target/604e/release/slip $BUILD/604-scratch/slip-c4
