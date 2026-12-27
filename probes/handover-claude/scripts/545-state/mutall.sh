#!/bin/bash
for b in U MM X F V C; do $BUILD/heavy.sh python3 $BUILD/target/545/work/mut.py $b >> $BUILD/target/545/mut/all.txt 2>&1; done; echo "mutants done" >> $BUILD/target/545/mut/all.txt
