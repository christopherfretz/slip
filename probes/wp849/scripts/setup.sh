#!/usr/bin/env bash
# setup.sh: the tree with the two source changes, configured, BasicTests built
set -euo pipefail
S=$RECIPE_WORK/standin; TREE=root; ROOT=$S/$TREE; L=$S/logs
cp -a "$SLIP_CORPUS_DIR/llvm/src" "$ROOT/src"; chmod -R u+w "$ROOT/src"
cd "$ROOT/src"
cp llvm/include/llvm/Support/Compiler.h "$S/work/Compiler.h.orig"; cp clang/lib/Basic/Targets.cpp "$S/work/Targets.cpp.orig"
patch -p1 < "$S/work/header.diff"
sed -i '97s/\bCCs\b/ccs/;98s/\bCCs\b/ccs/' clang/lib/Basic/Targets.cpp
! grep -n '\bCCs\b' clang/lib/Basic/Targets.cpp
date -u; tm_build cmake -S "$ROOT/src/llvm" -B "$ROOT/build" -G "Unix Makefiles" -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_STANDARD=17 \
  -DCMAKE_C_COMPILER=clang-19 -DCMAKE_CXX_COMPILER=clang++-19 -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DLLVM_ENABLE_PROJECTS=clang \
  -DLLVM_TARGETS_TO_BUILD="X86;AArch64" -DLLVM_INCLUDE_TESTS=ON -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF \
  -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF > "$L/cmake.log" 2>&1
date -u; tm_build /usr/bin/time -v make -C "$ROOT/build" --output-sync=target BasicTests > "$L/make-BasicTests.log" 2>&1
date -u; B=$ROOT/build/tools/clang/unittests/Basic/BasicTests
echo "listed $("$B" --gtest_list_tests | grep -c '^  ')"; "$B" > "$L/ref-run.txt" 2>&1 || true; tail -7 "$L/ref-run.txt"
