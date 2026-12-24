#!/bin/sh
# run.sh <slip binary> <standard> <empty|not-viable|tried>: the value before the
# move and after a whole move by hand, then how each mode ends.
set -eu
slip=$1 std=$2 form=$3
here=$(cd "$(dirname "$0")" && pwd)
values() {
  for cxx in clang++-19 g++-13 g++-14; do
    if $cxx -std="$std" -I. own/a.cpp -o x 2> /dev/null; then ./x && echo 0 || echo $?; else echo error; fi
  done | tr '\n' ' '
}
fresh() { d=$(mktemp -d); cp -r "$here/own" "$here/dep-$form/dep" "$d"; cd "$d"; }
fresh
before=$(values)
sed -i 's/legacy/acme/g' own/a.cpp
echo "$std $form: before $before; whole move by hand $(values)"
for mode in ordinary "--site-ladders --judge-rounds 20" "--judged-control --judge-rounds 40"; do
  fresh
  printf '[{"directory":"%s","file":"%s/own/a.cpp","arguments":["clang++-19","-std=%s","-I%s","-c","%s/own/a.cpp"]}]' \
    "$d" "$d" "$std" "$d" "$d" > cdb.json
  opts=$mode; [ "$mode" = ordinary ] && opts=
  SLIP_HARNESS=1 "$slip" migrate run --db cdb.json --from legacy --to acme \
    --owned own --readonly dep --closed-world --store st -j 2 \
    --patch p --summary q --relative-to "$d" $opts > log 2>&1 || true
  end=$(python3 -c 'import json; print(json.load(open("q")).get("stop_reason"))' 2>/dev/null || echo "no summary")
  after="nothing published"
  if [ -s p ]; then patch -s -p0 -i p; after="published, $(values)"; fi
  echo "$std $form [$mode] $end: $after"
done
