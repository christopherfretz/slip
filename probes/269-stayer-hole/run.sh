#!/bin/bash
# Usage: run.sh late|limit|llvm|llvm-stay
# Environment:
#   SLIP      a release `slip` built at the commit under test
#   CLANG     clang++ 19
#   OUT       an empty work directory
#   LLVM_SRC  (llvm, llvm-stay) an llvm-project 19.1.7 checkout
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case=$1
src=$OUT/src
mkdir -p "$src"
if [ "$case" = llvm ] || [ "$case" = llvm-stay ]; then
  grep -v '^#' "$here/llvm-files.txt" | while read -r f; do
    mkdir -p "$src/$(dirname "$f")"; cp "$LLVM_SRC/$f" "$src/$f"
  done
  tus=$(grep '\.cpp$' "$here/llvm-files.txt")
  std=-std=c++17; from=llvm; to=mason
  extra='"-DNDEBUG", "-fno-exceptions", "-fno-rtti"'
  owned="--owned $src/llvm/include/llvm/Demangle --owned $src/llvm/lib/Demangle"
  policy=""; [ "$case" = llvm-stay ] && policy="--policy $here/llvm-stay.policy"
  world="--closed-world --placement-assumptions"
else
  cp "$here/$case/use.cpp" "$src/use.cpp"
  tus=use.cpp; std=-std=c++20; from=legacy; to=acme; extra='"-w"'
  owned="--owned $src"; policy="--policy $here/$case/policy"; world=""
fi
{
  echo "["; sep=""
  for u in $tus; do
    printf '%s{"directory": "%s", "file": "%s/%s", "arguments": ["%s", "%s", "-I%s/llvm/include", %s, "-c", "%s/%s"]}\n' \
      "$sep" "$src" "$src" "$u" "$CLANG" "$std" "$src" "$extra" "$src" "$u"
    sep=","
  done
  echo "]"
} > "$OUT/cdb.json"
SLIP_HARNESS=1 "$SLIP" migrate run --db "$OUT/cdb.json" --from $from --to $to $policy $world $owned \
  --store "$OUT/store" --max-rounds 4 --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" \
  --declared "$OUT/declared.decl" --summary "$OUT/summary.json" --rounds-dir "$OUT/rounds" \
  --relative-to "$src" -j 1
for u in $tus; do
  "$CLANG" $std -fsyntax-only -w -I"$src/llvm/include" -ivfsoverlay "$OUT/vfs.json" "$src/$u" && echo "clang ok $u"
done
python3 -c "import json,sys;d=json.load(open(sys.argv[1]));print(d['stop_reason'],d['rounds_run'],[r.get('block_refusals') for r in d['rounds']])" "$OUT/summary.json"
grep -E '^[-+][^-+]' "$OUT/final.patch" | grep -E 'using namespace' || echo "no directive edited"
