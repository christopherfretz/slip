#!/bin/bash
# read-sides.sh <output prefix> <sides directory>: the two measures of a run, from the sides it left and from <prefix>.log.
#  1. progress lines ("Building X...", "Generating X") of the build's rules for the owned files the units read: 0 on the migrated side.
#  2. object files and compiles: the same on both sides. The baseline side is the control "without the key": the key does nothing to it, its
#     copy, configure and build calls are those of a run without the key, for the same goals.
o=$1 sides=$2
sed -n '/^generated: /,/^[^ ]/p' $o.log | sed -n 's#^  build/\(\S*\).*#\1#p' | sort -u > $o.owned
echo "owned files the units read: $(wc -l < $o.owned)"
for s in baseline migrated; do
  [ -d $sides/$s ] || { echo "$s: no side"; continue; }
  mkdir -p $o.logs/$s; cp $sides/$s/*.log $o.logs/$s/
  while read -r f; do grep -HE "(Building|Generating|Updating) ([^ ]*/)?$(basename "$f" | sed 's/[.+]/\\&/g')(\.\.\.|$|[ ,])" $sides/$s/*.log; done < $o.owned > $o.$s.rules
  (cd $sides/$s/build && find . -name '*.o' | sort) > $o.$s.objects
  grep -hoE 'Building (C|CXX|ASM) object .*' $sides/$s/*.log | sort > $o.$s.compiles
  echo "$s: $(wc -l < $o.$s.rules) progress lines for owned files (migrated must have 0, baseline more); $(wc -l < $o.$s.objects) objects; $(wc -l < $o.$s.compiles) compiles; CMake again in $(grep -lE 'Re-run' $sides/$s/*.log | wc -l) log(s); $(grep -hE '^CMAKE_CXX_COMPILER:' $sides/$s/build/CMakeCache.txt)"
done
for k in objects compiles; do
  [ -s $o.baseline.$k ] && [ -s $o.migrated.$k ] || { echo "$k: NOT COMPARED"; continue; }
  diff $o.baseline.$k $o.migrated.$k > $o.$k.diff && echo "$k: the same names on both sides" || { echo "$k: DIFFERENT, $o.$k.diff"; head -5 $o.$k.diff; }
done
