#!/bin/bash
# run.sh <slip binary> <new scratch dir> [label] [src|direct|own-file] [policy]: the
# judged control, the ladder loop and the ordinary loop at C++17, C++20 and C++23,
# and the value of each published image.
H=$(cd "$(dirname "$0")" && pwd); S=$1; W=$2; L=${3:-slip}; P=${4:-src}; Y=${5:-policy}
for std in 17 20 23; do
  for mode in "--judged-control --judge-rounds 40" "--site-ladders --judge-rounds 10" "--judge-rounds 10"; do
    name=${mode%%--judge-rounds*}; D=$W/$L-$P-$std-${name// /}; mkdir -p "$D"; cp -r "$H/$P" "$D/src"
    python3 - "$D" $std <<'P'
import json, sys
d, std = sys.argv[1:]
unit = lambda f: {"directory": d + "/src", "file": f, "arguments": ["clang++-19", "-std=c++" + std, "-c", f]}
json.dump([unit("m.cpp"), unit("b.cpp")], open(d + "/cdb.json", "w"))
P
    SLIP_HARNESS=1 "$S" migrate run --from legacy --to acme -j 1 $mode --policy "$H/$Y" \
      --db "$D/cdb.json" --owned "$D/src" --store "$D/store" --relative-to "$D/src" \
      --patch "$D/patch" --vfs "$D/vfs.json" --summary "$D/summary.json" > "$D/out" 2>&1
    echo "$L $P c++$std ${name:-ordinary} exit $?, $(python3 "$H/show.py" "$D/summary.json")"
    if [ -s "$D/patch" ]; then
      sed 's/^/    /' "$D/patch"
      cp -r "$D/src" "$D/image"; patch -s -p0 -d "$D/image" < "$D/patch"
      for c in g++-13 g++-14 clang++-19; do
        $c -std=c++$std "$D/image/m.cpp" "$D/image/b.cpp" -o "$D/prog" && { "$D/prog"; echo "    $c image returns $?"; }
      done
    else echo "    the patch is empty"; fi
  done
done
