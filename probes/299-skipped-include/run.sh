#!/bin/bash
# usage: run.sh <case dir holding pre/ post/ rule> [compiler flags...]
# Runs slip parse, declare and verify on <case>/pre/a.cpp against
# <case>/post with the rule in <case>/rule, one observer. Output in <case>/work.
# SLIP: the slip binary (default: slip on PATH).
set -e
SLIP=${SLIP:-slip}
D=$(realpath "$1"); shift
W=$D/work; rm -rf "$W"; mkdir -p "$W"; cd "$W"
FLAGS="-std=c++17 $*"
echo "[{\"directory\": \"$D/pre\", \"file\": \"a.cpp\", \"command\": \"clang++ $FLAGS -c a.cpp\"}]" > cdb.json
"$SLIP" parse --db cdb.json --store store -j 1 > parse.out
PLAN=$(grep '^plan ' parse.out | cut -d' ' -f2)
"$SLIP" declare --plan "$PLAN" --store store --from "$D/rule" --out d.decl \
  --owned "$D/pre" --root "$D/pre" --post "$D/post" > decl.out
"$SLIP" verify --plan "$PLAN" --store store --round 1 --declared d.decl \
  --root "$D/pre" --post "$D/post" --findings 100 --locate 100 --report rep.json -j 1 > verify.out || true
cat verify.out
