#!/bin/bash
# cases4.sh <n>: every case of slip-hook<n> in its own process, four at once
cd $BUILD/wt/758/crates/slip_cli; export B=$BUILD/758-scratch/slip-hook$1
grep -oE '\("wp758_\w+", \w+\)' tests/wp758_lost_reader.rs | grep -oE 'wp758_\w+' | xargs -P4 -I{} bash -c 's=$(date +%s); $B {} > $BUILD/758-scratch/case-{}.log 2>&1; rc=$?; echo "rc $rc $(( $(date +%s)-s )) s {}"'
