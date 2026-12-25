#!/bin/bash
# run.sh <slip> <program> <standard: 17, 20 or 23>: the run of the README, in a new folder under out/
set -eu
slip=$(realpath "$1") name=$2 std=$3
cd "$(dirname "$0")"; mkdir -p out; o=$(mktemp -d "out/$name-$std.XXXX"); cp -r "$name/before" "$o/s"; cd "$o"
cat > cdb.json <<EOF
[{"directory": "$PWD/s", "file": "own/m.cpp",
  "arguments": ["clang++-19", "-std=c++$std", "-I.", "-c", "own/m.cpp", "-o", "m.o"]}]
EOF
SLIP_HARNESS=1 "$slip" migrate run --closed-world --placement-assumptions --db cdb.json --from legacy --to acme \
  --owned "$PWD/s/own" --readonly "$PWD/s/dep" --store st -j 2 --judged-control --judge-rounds 30 \
  --relative-to "$PWD/s" --patch p --summary q.json
echo "in $PWD"
