#!/bin/bash
# usage: clang.sh <probe-dir>: builds pre and post with clang++-19 (flags from <probe>/flags) into an object
# and a shared object, and prints for each side: the object's GLOBAL/WEAK symbols (bind:visibility:ndx:name)
# and the shared object's dynamic symbols (nm -D), demangled with legacy:: mapped to acme::, so a changed
# meaning shows as a difference. Prints SAME or DIFFER.
set -u
P=$(cd "$1" && pwd); name=$(basename $P)
EXTRA=$( [ -f $P/flags ] && cat $P/flags || true)
W=/build/slip-helper/zz-review-268/clang/$name; mkdir -p $W
for side in pre post; do
  o=$W/$side.o; so=$W/$side.so; : > $W/$side.txt
  srcs=$(ls $P/$side/*.cpp)
  if clang++-19 -std=c++20 -fPIC -Wno-everything -Wdeprecated-declarations $EXTRA -I$P/dep -I$P/$side -c $srcs -o $o 2>$W/$side.err; then
    readelf -sW $o | awk '($5=="GLOBAL"||$5=="WEAK") {print $5":"$6":"($7=="UND"?"UND":"DEF")":"$8}' | sort >> $W/$side.raw
    if clang++-19 -shared -fuse-ld=lld -Wl,--no-undefined-version $o -o $so 2>$W/$side.lerr; then
      nm -D $so | awk '{print "dyn:"$NF":"($1=="U"?"U":$(NF-1))}' >> $W/$side.raw
    else echo "LINK-FAIL $(head -1 $W/$side.lerr)" >> $W/$side.raw; fi
  else echo "COMPILE-FAIL $(grep -m1 error: $W/$side.err)" >> $W/$side.raw; fi
  echo "depr=$(grep -c 'is deprecated' $W/$side.err)" >> $W/$side.raw
  c++filt < $W/$side.raw | sed 's/legacy::/acme::/g' | sort > $W/$side.txt; rm -f $W/$side.raw
done
if cmp -s $W/pre.txt $W/post.txt; then echo "[$name] clang SAME"; else echo "[$name] clang DIFFER"; diff $W/pre.txt $W/post.txt | grep '^[<>]' | sed 's/^/   /'; fi
