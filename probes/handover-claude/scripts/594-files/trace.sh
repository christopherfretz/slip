# trace.sh <slip with mut1.py> <M594> <program>...: Kiln's NamespaceDef rows, Slip's candidates, members rows, role rows (m.cpp)
. $ENV_FILE; S=$1; M=$2; shift 2; HERE=$(dirname $0)
for n in "$@"; do d=$BUILD/target/594/probe/tr-$n; mkdir -p $d; echo "=== $n [M594=$M]"
python3 - $HERE $n $d <<'E'
import sys,json,os; sys.path.insert(0,sys.argv[1]); from progs import P
n,d=sys.argv[2:]; os.makedirs(d+'/src',exist_ok=True); cdb=[]
for f,t in P[n].items():
    if f=='policy': continue
    open(f'{d}/src/{f}','w').write(t)
    if f.endswith('.cpp'): cdb.append({'directory':d+'/src','file':f'{d}/src/{f}','arguments':['clang++-19','-std=c++20','-I'+d+'/src','-c',f'{d}/src/{f}']})
json.dump(cdb,open(d+'/cdb.json','w'))
E
sed 's/^/   /' $d/src/m.cpp
rm -f $d/trace; D594=$d/trace M594=$M SLIP_HARNESS=1 $S migrate run --from legacy --to acme -j 1 --db $d/cdb.json --owned $d/src --store $d/st --summary $d/s.json --relative-to $d/src --patch $d/p --vfs $d/v.json >/dev/null 2>&1
sed "s,$BUILD[^ ]*src/,," $d/trace | awk "!s[\$0]++"
find $d/st -mindepth 1 -delete; done
