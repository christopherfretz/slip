# runp.sh <exe> <tag> <case> <e|l> <std>: case dir with a.cpp and maybe dep/dep.h (read-only)
exe=$1; d=$BUILD/scratch/cut/r/$2; s=$NOTES/802-files/hosted-4ffc/p/$3; std=$5
[ -e $d ] && { echo "$d exists"; exit 1; }
mkdir -p $d; cp -r $s $d/src
printf '[{"directory":"%s","file":"a.cpp","arguments":["g++-13","-std=%s","-I.","-c","a.cpp"]}]' $d/src $std > $d/cdb.json
[ $4 = e ] && M="--judged-control --judge-rounds 40" || M="--site-ladders --judge-rounds 20"
R=; [ -d $d/src/dep ] && R="--readonly $d/src/dep"
env -u MAKEFLAGS -u CARGO_MAKEFLAGS -u JOBSERVER_FIFO SLIP_HARNESS=1 $exe migrate run --db $d/cdb.json --from legacy --to acme --owned $d/src/a.cpp $R --closed-world --store $d/st -j 1 --patch $d/p --summary $d/q --relative-to $d/src $M > $d/out 2>&1; rc=$?
v() { for c in g++-13 g++-14 clang++-19; do (cd $d/src; $c -std=$std -w -I. a.cpp -o ../x 2>/dev/null && ../x >/dev/null; echo -n "$? "); done; }
a=$(v); if [ -s $d/p ]; then (cd $d/src; patch -s -p0 -i $d/p); b="-> $(v)"; else b="-> nothing"; fi
echo "$2 rc=$rc $(python3 -c "import json;print(json.load(open('$d/q')).get('stop_reason'))") src $a $b"
