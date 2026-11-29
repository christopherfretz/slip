#!/bin/bash
# usage: zz_count.sh <binary> <out>
P=/build/slip-helper/corpus/llvm/slip-store/plans/0867752ff07c5de48a4ac420d0e1dfc8c5a41165a2c1eadc3ab86b19d6fe6b10.plan
B=$1; OUT=$2; : > $OUT
for f in CommandLine.cpp APFloat.cpp VirtualFileSystem.cpp Path.cpp raw_ostream.cpp YAMLParser.cpp JSON.cpp StringRef.cpp APInt.cpp KnownBits.cpp; do
  s=$(date +%s.%N)
  r=$(ZZ208_COUNT=1 SLIP_PLAN=$P SLIP_ONLY=lib/Support/$f /Volumes/AgentWork/slip-helper/scripts/capped-run.sh $B 2>&1 | grep -E "ZZCOUNT|^status")
  e=$(date +%s.%N)
  echo "$f $(python3 -c "print(round($e-$s,1))") $r" | tr '\n' ' ' >> $OUT; echo >> $OUT
done
echo DONE >> $OUT
