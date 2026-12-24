#!/bin/sh
# run.sh <slip binary> <standard> [empty|none|nothing-stays]: how the engine
# and the ordinary mode end, with the values before and in what is published.
set -eu
slip=$1 std=$2 form=${3:-empty}
here=$(cd "$(dirname "$0")" && pwd)
values() {
  for cxx in clang++-19 g++-13; do
    if $cxx -std="$std" -I. own/a.cpp -o x 2> /dev/null; then ./x && echo 0 || echo $?; else echo error; fi
  done | tr '\n' ' '
}
for mode in "--judged-control --judge-rounds 40" ordinary; do
  d=$(mktemp -d); cp -r "$here/own" "$here/dep" "$d"; cd "$d"
  [ "$form" = none ] && echo '#pragma once' > dep/d.h
  [ "$form" = nothing-stays ] && sed -i -e '/keep\.h/d' -e 's/Kept k; //' own/a.cpp
  before=$(values)
  printf '[{"directory":"%s","file":"%s/own/a.cpp","arguments":["clang++-19","-std=%s","-I%s","-c","%s/own/a.cpp"]}]' \
    "$d" "$d" "$std" "$d" "$d" > cdb.json
  opts=$mode; [ "$mode" = ordinary ] && opts=
  SLIP_HARNESS=1 "$slip" migrate run --db cdb.json --from legacy --to acme \
    --owned own --readonly dep --closed-world --store st -j 2 \
    --patch p --summary q --relative-to "$d" $opts > log 2>&1 || true
  end=$(python3 -c 'import json; print(json.load(open("q")).get("stop_reason"))' 2>/dev/null || echo "no summary")
  after="nothing published"
  if [ -s p ]; then patch -s -p0 -i p; after="published, $(values)"; fi
  echo "$std $form [$mode] before $before; $end: $after"
done
