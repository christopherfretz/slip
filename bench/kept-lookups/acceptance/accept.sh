#!/bin/bash
# accept.sh <gcc|clang> <before|after>: configure, build LLVMSupport + SupportTests, run it. C++17, the empty opening forced in, before and after alike.
# before: the unchanged corpus sources; after: @ACCEPT@/after (patched copy, see after.sh). Marks in done.
A=@ACCEPT@; c=$1 s=$2; B=$A/$c-$s; t=$A/done
case $c in gcc) CC=/usr/bin/gcc-13 CXX=/usr/bin/g++-13;; clang) CC=/usr/bin/clang-19 CXX=/usr/bin/clang++-19;; esac
[ $s = before ] && S=@TREE@/llvm || S=$A/$s/llvm
X=(); [ $s != before ] && X=(-DLLVM_TABLEGEN=$A/tg.sh)
m(){ echo "$c $s $1 rc $2 ${3}s $(date +%T)" >> $t; [ $2 = 0 ] || exit 1; }
T=$SECONDS; cmake -S $S -B $B -G 'Unix Makefiles' -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_COMPILER=$CC -DCMAKE_CXX_COMPILER=$CXX -DCMAKE_CXX_STANDARD=17 "-DCMAKE_CXX_FLAGS=-include @WORK@/runner/v1.h" -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
 '-DLLVM_TARGETS_TO_BUILD=X86;AArch64' -DLLVM_INCLUDE_TESTS=ON -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF "${X[@]}" > $A/$c-$s.configure.log 2>&1; m configure $? $((SECONDS-T))
T=$SECONDS; make -C $B LLVMSupport > $A/$c-$s.support.log 2>&1; m LLVMSupport $? $((SECONDS-T))
T=$SECONDS; make -k -C $B SupportTests > $A/$c-$s.build.log 2>&1; m SupportTests $? $((SECONDS-T))
T=$SECONDS; mkdir -p $B/tmp; (cd $B/unittests/Support && env -u MAKEFLAGS TMPDIR=$B/tmp GTEST_COLOR=no nice -n 10 timeout 900 ./SupportTests) > $A/$c-$s.tests.log 2>&1; m tests-run $? $((SECONDS-T))
