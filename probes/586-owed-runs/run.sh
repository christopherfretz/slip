#!/bin/bash
# run.sh <tree> <target> <clang|gxx> <output prefix>: one whole run of a corpus
# target with the judged engine, and the two measures of its builds.
# <tree> is a clean checkout of the commit under test with a configured corpus
# (configure it WITHOUT this script). CARGO_TARGET_DIR has to be set. gxx: the
# builds of both sides get gcc-14 and g++-14 from a `cmake` on PATH that adds
# them to every configure call; slip and the judges keep the target's compiler.
# <output prefix> is an absolute path outside the tree.
tree=$1 target=$2 cc=$3 o=$4
here=$(cd "$(dirname "$0")" && pwd)
: "${CARGO_TARGET_DIR:?set it}"
sides=$CARGO_TARGET_DIR/corpus-targets/$target
cd "$tree" || exit 1
cargo build --release -p slip_cli -p xtask && cargo build -p xtask || exit 1
for s in baseline migrated; do
  [ ! -e "$sides/$s" ] || { echo "sides of an earlier run in $sides: read or remove them first"; exit 1; }
done
P=$PATH
case $cc in
clang) ;;
gxx)
  real=$(command -v cmake) && mkdir -p "$o.bin" || exit 1
  { echo '#!/bin/sh'
    echo "for a; do [ \"\$a\" = -S ] && exec $real \"\$@\" -DCMAKE_C_COMPILER=$(command -v gcc-14) -DCMAKE_CXX_COMPILER=$(command -v g++-14); done"
    echo "exec $real \"\$@\""; } > "$o.bin/cmake"
  chmod +x "$o.bin/cmake"; P=$o.bin:$PATH ;;
*) echo "clang or gxx"; exit 2 ;;
esac
echo "=== $target $cc $(git rev-parse HEAD)"
PATH=$P cargo xtask corpus target run "$target" --keep --fresh-baseline --verify-timeout 3600 \
  --judged-control --judge-rounds 40 > "$o.log" 2>&1
rc=$?
echo "=== exit $rc"
grep -E '^target=' "$o.log"
grep -nE 'frozen-changed|frozen-missing|witness-failed|tree-not-fresh|migration changed nothing|^generated:|^migrated:|not same|differ' "$o.log" | cut -c1-300 | head -40
bash "$here/read-sides.sh" "$o" "$sides"
exit $rc
