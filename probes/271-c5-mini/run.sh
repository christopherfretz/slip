#!/bin/bash
# usage: run.sh <work dir> <rounds>
#   env: SRC  = root of an LLVM 19.1.7 tree holding at least files.txt (llvm/, third-party/,
#               the generated llvm/Config headers under GEN_DIR, default "build")
#        SLIP = the slip binary (release build of the commit under test)
#        M1_C5_PER_FILE=1 enables the probe mutant (m1-c5-per-file.patch applied).
# Writes <work dir>/{cdb.json,store,final.patch,summary.json,rounds,out.log,err.log}.
set -u
W=$1; ROUNDS=$2; S=$SRC; GEN=${GEN_DIR:-build}   # generated config headers, under the tree root
UNITS="llvm/lib/Support/CommandLine.cpp llvm/unittests/Support/CommandLineTest.cpp"
FLAGS='"-D_GNU_SOURCE", "-D__STDC_CONSTANT_MACROS", "-D__STDC_FORMAT_MACROS", "-D__STDC_LIMIT_MACROS", "-DGTEST_HAS_RTTI=0", "-O3", "-DNDEBUG", "-fPIC", "-fno-exceptions", "-funwind-tables", "-fno-rtti"'
mkdir -p "$W"
{
  echo "["; first=1
  for u in $UNITS; do
    [ $first = 1 ] || echo ","; first=0
    printf '{"directory": "%s", "file": "%s/%s", "arguments": ["clang++", "-std=c++17", "-I%s/llvm/include", "-I%s/%s/include", "-I%s/third-party/unittest/googletest/include", "-I%s/third-party/unittest/googlemock/include", %s, "-c", "%s/%s"]}' \
      "$S" "$S" "$u" "$S" "$S" "$GEN" "$S" "$S" "$FLAGS" "$S" "$u"
  done
  echo "]"
} > "$W/cdb.json"
OWN=""
for p in llvm/include/llvm/ADT llvm/include/llvm/BinaryFormat llvm/include/llvm/Bitstream llvm/include/llvm/Config \
         llvm/include/llvm/Demangle llvm/include/llvm/IR llvm/include/llvm/Object llvm/include/llvm/Remarks \
         llvm/include/llvm/Support llvm/include/llvm/TableGen llvm/include/llvm/TargetParser \
         llvm/include/llvm/Testing/Support llvm/lib/BinaryFormat llvm/lib/Demangle llvm/lib/IR llvm/lib/Support \
         llvm/lib/TargetParser llvm/unittests/Support third-party/unittest; do
  [ -e "$S/$p" ] && OWN="$OWN --owned $S/$p"
done
cd "$W" && "$SLIP" migrate run --db "$W/cdb.json" --from llvm --to mason \
  --store "$W/store" --max-rounds "$ROUNDS" --patch "$W/final.patch" --vfs "$W/vfs.json" \
  --summary "$W/summary.json" --rounds-dir "$W/rounds" --relative-to "$S" -j 1 \
  --closed-world --placement-assumptions --rebuilt "$S/$GEN" --declared "$W/declared.decl" \
  $OWN > "$W/out.log" 2> "$W/err.log"
echo "exit $?" | tee -a "$W/out.log"
