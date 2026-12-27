#!/bin/bash
# after.sh <run dir> : a copy of the sources with the published patch, for accept.sh
A=$BUILD/755-accept; S=$BUILD/corpus755/llvm/src; R=$1; T=$SECONDS
[ -z "$(ls -A $A/after)" ] || find $A/after -mindepth 1 -delete
for d in cmake third-party llvm; do cp -a $S/$d $A/after/; done
mkdir -p $A/after/runtimes; cp -a $S/runtimes/. $A/after/runtimes/ 2>/dev/null
(cd $A/after && patch -s -p0 < $R/final.patch); r=$?; echo "after tree rc $r files $(grep -c '^+++ ' $R/final.patch) rej $(find $A/after -name '*.rej' | wc -l) $((SECONDS-T))s $(date +%T)" >> $A/done
