#!/bin/bash
# the count on the lambda program and on its twin without a lambda
W=${W:-/tmp/defaults-try}; H=$(cd "$(dirname "$0")" && pwd); EXE=${1:?slip binary}
for t in lambda plain one; do
 d=$W/$t; mkdir -p $d/src $d/n; find $d/n -mindepth 1 -delete; [ -d $d/st ] && find $d/st -mindepth 1 -delete
 case $t in lambda) x='[] { return 5; }()';; *) x=5;; esac
 two="namespace two { extern \"C\" int pick(int, int = $x); }"; [ $t = one ] && two='namespace two { extern "C" int pick(int, int); }'
 cat > $d/src/m.cpp <<C
namespace one { extern "C" int pick(int, int = 9); }
$two
extern "C" int pick(int a, int b) { return a + b; }
namespace legacy { struct User { int v = 1; }; }
int main() { legacy::User u; (void)one::pick(1); return two::pick(u.v$([ $t = one ] && echo , 5)); }
C
 echo "[{\"directory\":\"$d/src\",\"file\":\"m.cpp\",\"arguments\":[\"clang++-19\",\"-std=c++17\",\"-c\",\"m.cpp\",\"-o\",\"m.o\"]}]" > $d/cdb.json
 (cd $d; SLIP_HARNESS=1 SLIP_DEFAULTS=$d/n $EXE migrate run --closed-world --db $d/cdb.json --from legacy --to acme --owned $d/src --store $d/st -j 2 --patch $d/p --summary $d/q --relative-to $d/src --judged-control > $d/log 2>&1; echo "$t rc $? $(python3 -c 'import json;print(json.load(open("q"))["stop_reason"])')")
 head -q -n2 $d/n/*.txt | sort -u | cut -c1-200; bash $H/sum-defaults.sh $d/n
done
