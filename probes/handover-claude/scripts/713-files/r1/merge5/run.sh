set -u; B=$1; MODE=$2; STD=$3; CXX=$4; TAG=$5; VAR=$6; W=$BUILD/scratch/merge5/$TAG; mkdir -p $W/s/own $W/s/dep; cd $W/s
printf '#pragma once\nnamespace legacy { __attribute__((noinline)) inline int f(int x) { return x + 7; } struct Q { int v = 1; }; }\n' > own/a.h
case $VAR in
 def) printf '#pragma once\nnamespace acme { __attribute__((noinline)) inline int f(int x) { return x + 50; } }\n' > dep/d.h;;
 nohdr) printf '#pragma once\nint viadep(int);\n' > dep/d.h; printf 'namespace acme { __attribute__((noinline)) inline int f(int x) { return x + 50; } }\nint viadep(int x) { return acme::f(x); }\n' > dep/d.cpp;;
esac
[ -f dep/d.cpp ] || printf 'int dep_unit() { return 0; }\n' > dep/d.cpp
printf '#include "own/a.h"\nint a() { return legacy::f(0) + legacy::Q{}.v - 1; }\n' > own/a.cpp
if [ $VAR = def ]; then printf '#include "dep/d.h"\nint b() { return acme::f(0); }\n' > own/b.cpp; else printf '#include "dep/d.h"\nint b() { return viadep(0); }\n' > own/b.cpp; fi
printf 'int a(); int b();\nint main() { return a() == 7 && b() == 50 ? 5 : 90 + (a() == 7) + 2 * (b() == 50); }\n' > own/m.cpp
python3 - $W/s $CXX $STD > ../cdb.json <<'P'
import sys,json
r,c,s=sys.argv[1:]
print(json.dumps([{"directory":r,"file":f"{r}/{f}","arguments":[c,"-std="+s,"-I"+r,"-c",f"{r}/{f}","-o","/dev/null"]} for f in ("own/a.cpp","own/b.cpp","own/m.cpp","dep/d.cpp")]))
P
val() { for o in "own/a.cpp own/b.cpp" "own/b.cpp own/a.cpp"; do (cd $1; $CXX -std=$STD -I. own/m.cpp $o dep/d.cpp -o ../x.exe && { ../x.exe; echo -n "$? "; }); done; }
unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1
case $MODE in engine) M="--judged-control --judge-rounds 40";; ladders) M="--site-ladders --judge-rounds 20";; *) M="";; esac
$B migrate run --db ../cdb.json --from legacy --to acme --owned $W/s/own --readonly $W/s/dep --closed-world --store ../st -j 2 --patch ../p --summary ../q --relative-to $W/s $M > ../out 2>&1; rc=$?
a=$(val $W/s); rm -rf $W/i; cp -r $W/s $W/i; (cd $W/i && [ -s ../p ] && patch -p0 -s < ../p); b=$(val $W/i)
echo "$TAG rc $rc $(python3 -c "import json;q=json.load(open('$W/q'));print(q.get('stop_reason'))" 2>&1 | tail -1) patch $(stat -c %s $W/p 2>/dev/null) value $a -> $b"
