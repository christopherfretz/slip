set -u; B=$1; MODE=$2; STD=$3; CXX=$4; TAG=$5; VAR=$6; W=$BUILD/scratch/reqlambda/$TAG; mkdir -p $W/s/own $W/s/dep; cd $W/s
printf '#pragma once\nconstexpr int f(...) { return 1; }\n' > dep/f.h
printf '#pragma once\nnamespace acme { template <class X> constexpr int f(X) { return 2; } }\n' > dep/late.h
L='[](auto a) { struct L { int v; }; return f(L{}, a); }(T())'
case $VAR in
 req) K="template <class T> requires ([] { struct L { int v; }; return f(L{}); }() == 1) constexpr int k(T) { return 5; }";;
 body) K="template <class T> constexpr int k(T) { return $L == 1 ? 5 : 9; }";;
esac
printf "#pragma once\nnamespace legacy {\n%s\n}\n" "$K" > own/k.h
printf '#include "dep/f.h"\n#include "own/k.h"\n#include "dep/late.h"\ntemplate <class T> int ask(T t) { if constexpr (requires { legacy::k(t); }) return 5; else return 9; }\nint main() { return ask(0); }\n' > own/m.cpp
python3 - $W/s $CXX $STD > ../cdb.json <<'P'
import sys,json
r,c,s=sys.argv[1:]
print(json.dumps([{"directory":r,"file":f"{r}/own/m.cpp","arguments":[c,"-std="+s,"-I"+r,"-c",f"{r}/own/m.cpp","-o","/dev/null"]}]))
P
val() { for c in clang++-19 g++-13 g++-14; do (cd $1; $c -std=$STD -w -I. own/m.cpp -o ../x.exe 2>../cc.err && { ../x.exe; echo -n "$? "; } || echo -n "NC "); done; }
unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1
case $MODE in engine) M="--judged-control --judge-rounds 40";; ladders) M="--site-ladders --judge-rounds 20";; *) M="";; esac
$B migrate run --db ../cdb.json --from legacy --to acme --owned $W/s/own --readonly $W/s/dep --closed-world --store ../st -j 2 --patch ../p --summary ../q --relative-to $W/s $M > ../out 2>&1; rc=$?
a=$(val $W/s); rm -rf $W/i; cp -r $W/s $W/i; (cd $W/i && [ -s ../p ] && patch -p0 -s < ../p); b=$(val $W/i)
echo "$TAG rc $rc $(python3 -c "import json;q=json.load(open('$W/q'));print(q.get('stop_reason'))" 2>&1 | tail -1) patch $(stat -c %s $W/p 2>/dev/null) value $a -> $b"
