#!/bin/sh
# run.sh <slip binary> <standard> <comment|empty|member>: prints how each mode ends.
set -eu
slip=$1 std=$2 form=$3
here=$(cd "$(dirname "$0")" && pwd)
for mode in ordinary "--site-ladders --judge-rounds 20" "--judged-control --judge-rounds 40"; do
  d=$(mktemp -d)
  cp -r "$here/own" "$here/dep-$form/dep" "$d"
  cd "$d"
  printf '[{"directory":"%s","file":"%s/own/a.cpp","arguments":["clang++-19","-std=%s","-I%s","-c","%s/own/a.cpp"]}]' \
    "$d" "$d" "$std" "$d" "$d" > cdb.json
  opts=$mode; [ "$mode" = ordinary ] && opts=
  SLIP_HARNESS=1 "$slip" migrate run --db cdb.json --from legacy --to acme \
    --owned own --readonly dep --closed-world --store st -j 2 \
    --patch p --summary q --relative-to "$d" $opts > log 2>&1 || true
  end=$(python3 -c 'import json; print(json.load(open("q")).get("stop_reason"))' 2>/dev/null || echo "no summary")
  after=-
  if [ -s p ]; then
    patch -s -p0 -i p
    clang++-19 -std="$std" -I. own/a.cpp -o x && after=$(./x; echo $?)
  fi
  echo "$std $form [$mode] $end, value after: $after"
done
