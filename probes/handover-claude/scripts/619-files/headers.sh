unset MAKEFLAGS CARGO_MAKEFLAGS JOBSERVER_FIFO SLIP_JOBSERVER_FIFO; export SLIP_HARNESS=1
one() { h=$1 std=$2 n=$3 bin=$4; d=$PWD/hdr/$h-$std-$n; mkdir -p $d/s; cat > $d/s/m.cpp <<X
#include <$h>
namespace legacy { struct E { int v; }; inline int f(const E& e) { return e.v; } }
int main() { return legacy::f(legacy::E{7}); }
X
echo "[{\"directory\":\"$d/s\",\"file\":\"m.cpp\",\"arguments\":[\"clang++\",\"-std=$std\",\"-c\",\"m.cpp\"]}]" > $d/cdb.json; r=
for m in ord lad; do x=; [ $m = lad ] && x="--site-ladders --judge-rounds 10"; [ -e $d/$m.json ] || nice timeout 100 $bin migrate run --closed-world --db $d/cdb.json --from legacy --to acme --owned $d/s --store $d/st$m -j 1 --patch $d/$m.patch --summary $d/$m.json $x >/dev/null 2>$d/$m.err
r="$r $m=$([ -s $d/$m.patch ] && echo published || echo nothing)($(python3 -I -c "import json;print(json.load(open('$d/$m.json')).get('stop_reason'))" 2>/dev/null))"; done; echo "$n $h $std:$r"; }
export -f one; N=$BUILD/target/617m/release/slip; O=$BUILD/609-scratch/slip-main-48cf
for h in vector memory string; do for s in c++17 c++20 c++23; do echo "$h $s new $N"; done; done > hdr/l; echo "vector c++23 old $O" >> hdr/l; xargs -P 5 -L1 bash -c 'one "$0" "$1" "$2" "$3"' < hdr/l | sort
