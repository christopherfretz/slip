#!/usr/bin/env bash
# LLVM tree: copy, configure, build BasicTests, unmoved test run
set -euo pipefail
source WORKSPACE/project-recipe/env.sh
export ROOT=$RECIPE_WORK/standin/tree WORK=$RECIPE_WORK/standin/work
LOGS=$WORK/setup-logs
date -u +%FT%TZ > $LOGS/start
/usr/bin/time -v -o $LOGS/time-cp.txt cp -a "$SLIP_CORPUS_DIR/llvm/src" "$ROOT/src"
tm_build /usr/bin/time -v -o $LOGS/time-cmake.txt cmake -S "$ROOT/src/llvm" -B "$ROOT/build" -G "Unix Makefiles" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_CXX_STANDARD=17 -DCMAKE_C_COMPILER=clang-19 -DCMAKE_CXX_COMPILER=clang++-19 \
  -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DLLVM_ENABLE_PROJECTS=clang -DLLVM_TARGETS_TO_BUILD="X86;AArch64" \
  -DLLVM_INCLUDE_TESTS=ON -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_ENABLE_ZLIB=OFF \
  -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF > $LOGS/cmake.log 2>&1
echo "cmake done"
tm_build /usr/bin/time -v -o $LOGS/time-make.txt make -C "$ROOT/build" --output-sync=target BasicTests > $LOGS/make-BasicTests.log 2>&1
echo "make done"
BIN=$ROOT/build/tools/clang/unittests/Basic/BasicTests
"$BIN" --gtest_list_tests > $LOGS/ref-list.txt 2>&1
"$BIN" > $LOGS/ref-run.txt 2>&1 || echo "BasicTests exit $?"
date -u +%FT%TZ > $LOGS/end
grep -c '^  ' $LOGS/ref-list.txt; tail -8 $LOGS/ref-run.txt
