#!/bin/bash
# usage: zz_time.sh <binary> <out> ; times map_unit (debug) on 10 lib/Support TUs, 2 reps
P=/build/slip-helper/corpus/llvm/slip-store/plans/0867752ff07c5de48a4ac420d0e1dfc8c5a41165a2c1eadc3ab86b19d6fe6b10.plan
B=$1; OUT=$2; : > $OUT
for rep in 1 2; do
for f in CommandLine.cpp APFloat.cpp VirtualFileSystem.cpp Path.cpp raw_ostream.cpp YAMLParser.cpp JSON.cpp StringRef.cpp APInt.cpp KnownBits.cpp; do
  r=$(SLIP_PLAN=$P SLIP_ONLY=lib/Support/$f /Volumes/AgentWork/slip-helper/scripts/capped-run.sh $B 2>&1 | grep -E "ZZTIME|^status" | tr '\n' ' ')
  echo "$rep $f $r" >> $OUT
done; done
echo DONE >> $OUT
