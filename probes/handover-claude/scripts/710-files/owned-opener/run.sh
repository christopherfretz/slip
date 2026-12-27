set -u; B=$1; MODE=$2; STD=$3; CXX=$4; VAR=$5; W=$BUILD/scratch/owned465/$6; mkdir -p $W/s/code/own $W/s/dep/x; cd $W/s
printf '#pragma once\nnamespace legacy { inline int size(int x) { return x + 3; } }\n' > code/own/own.h
printf '#pragma once\n#define OWN_NS legacy::size\n' > code/own/hook.h
printf '#pragma once\n#define OWN_S2(x) #x\n#define OWN_S(x) OWN_S2(x)\n#if __has_include(OWN_S(dep/x/OWN_NS.h))\n#define DEP_L\n#endif\n' > code/own/cond.h
if [ $VAR = twin ]; then python3 - > code/own/line.h <<'P'
z="namespace dep { inline int z() { return __builtin_LINE() > 80 ? 1 : 90; } }\n"
print("#pragma once\n#ifdef DEP_L\n"+z+"#else\n"+"\n"*80+z+"#endif")
P
else printf '#pragma once\n#ifdef DEP_L\n#line 90\n#else\n#line 7\n#endif\nnamespace dep {\ninline int l(int v = __builtin_LINE()) { return v; }\ninline int z() { return l() > 80 ? 90 : 1; }\n}\n' > code/own/line.h; fi
printf '#include "own/own.h"\n#include "own/hook.h"\nint b();\ninline int w() { return OWN_NS(2); }\nint main() { return legacy::size(1) + b(); }\n' > code/m.cpp
printf '#include "own/hook.h"\n#include "own/cond.h"\n#include "own/line.h"\nint b() { return dep::z(); }\n' > code/b.cpp
: > "dep/x/::acme::size.h"; printf 'int dep_unit() { return 0; }\n' > dep/dep.cpp
python3 - $W/s $CXX $STD > ../cdb.json <<'P'
import sys,json
r,c,s=sys.argv[1:]
print(json.dumps([{"directory":r,"file":f"{r}/{f}","arguments":[c,"-std="+s,"-I"+r,"-I"+r+"/code","-c",f"{r}/{f}","-o",f"/dev/null"]} for f in ("code/m.cpp","code/b.cpp","dep/dep.cpp")]))
P
val() { $CXX -std=$STD -I$1 -I$1/code $1/code/m.cpp $1/code/b.cpp -o $1.exe && { $1.exe; echo $?; }; }
unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO; export SLIP_HARNESS=1
case $MODE in engine) M="--judged-control --judge-rounds 40";; ladders) M="--site-ladders --judge-rounds 20";; *) M="";; esac
$B migrate run --db ../cdb.json --from legacy --to acme --owned $W/s/code --readonly $W/s/dep --closed-world --store ../st -j 2 --patch ../p --summary ../q --relative-to $W/s $M > ../out 2>&1; rc=$?
a=$(val $W/s); cp -r $W/s $W/i; (cd $W/i && [ -s ../p ] && patch -p0 -s < ../p); b=$(val $W/i)
echo "$6 rc $rc $(python3 -c "import json;q=json.load(open('$W/q'));print(q.get('stop_reason'))" 2>&1 | tail -1) patch $(stat -c %s $W/p 2>/dev/null) value $a -> $b"
