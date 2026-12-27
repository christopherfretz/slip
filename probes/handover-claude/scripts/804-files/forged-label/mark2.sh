# mark.sh name cc std octal kind(wrong|right)
d=$BUILD/scratch/mark2/$1; mkdir -p $d/src/dep; 
if [ $5 = wrong ]; then echo 'namespace acme { namespace { typedef int S; } }' > $d/src/dep/dep.h; else echo '' > $d/src/dep/dep.h; fi
{ echo '#include "dep/dep.h"'; tail -n +2 $BUILD/scratch/f1s.cpp; } > $d/src/m.cpp
printf '[{"directory":"%s","file":"m.cpp","arguments":["%s","-std=%s","-c","m.cpp"]}]' $d/src $2 $3 > $d/cdb.json
env -u MAKEFLAGS -u CARGO_MAKEFLAGS -u JOBSERVER_FIFO SLIP_HARNESS=1 ${BIN:-$BUILD/scratch/slip-713r-0715} migrate run --db $d/cdb.json --from legacy --to acme --owned $d/src --readonly $d/src/dep --closed-world --store $d/st -j 1 --patch $d/p --summary $d/q --relative-to $d/src $6 > $d/out 2>&1; rc=$?
v=$($2 -std=$3 $d/src/m.cpp -o $d/b 2>/dev/null; $d/b; echo $?); a=-; if [ -s $d/p ]; then rm -rf $d/post; cp -r $d/src $d/post; (cd $d/post && patch -s -p0 < $d/p); a=$($2 -std=$3 $d/post/m.cpp -o $d/a 2>/dev/null; $d/a; echo $?); fi
echo "$1 $2 $5 rc $rc before $v after $a patch $(stat -c %s $d/p 2>/dev/null) $(grep -aE 'held|differ|refus' $d/out | head -1 | cut -c1-160)"
