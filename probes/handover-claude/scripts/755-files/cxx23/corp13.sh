# corp13.sh: two copies of the corpus for gnu++23 + libstdc++ 13, configured for real by g++-13 (level 22) and by clang++-19 with --gcc-install-dir (level 19)
set -e
. $ENV_FILE; T=$BUILD/755-scratch/t.done; G=/usr/lib/gcc/x86_64-linux-gnu/13
for w in g clang; do R=$BUILD/corpus13$w; mkdir -p $R/llvm
nice cp -a $BUILD/corpus/llvm/src $R/llvm/src; cp -a $BUILD/corpus/llvm/*.stamp $BUILD/corpus/llvm/fetch.log $R/llvm/
sed -i "s#$BUILD/corpus/#$R/#g" $R/llvm/configure.stamp $R/llvm/generate.stamp $R/llvm/fetch.stamp
[ $w = g ] && C=(-DCMAKE_C_COMPILER=/usr/bin/gcc-13 -DCMAKE_CXX_COMPILER=/usr/bin/g++-13) || C=(-DCMAKE_C_COMPILER=/usr/bin/clang-19 -DCMAKE_CXX_COMPILER=/usr/bin/clang++-19 "-DCMAKE_CXX_FLAGS=--gcc-install-dir=$G" "-DCMAKE_C_FLAGS=--gcc-install-dir=$G")
cmake -S $R/llvm/src/llvm -B $R/llvm$BUILD -G 'Unix Makefiles' -DCMAKE_BUILD_TYPE=Release "${C[@]}" -DCMAKE_CXX_STANDARD=23 -DCMAKE_EXPORT_COMPILE_COMMANDS=ON '-DLLVM_TARGETS_TO_BUILD=X86;AArch64' -DLLVM_INCLUDE_TESTS=ON -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF > $BUILD/755-scratch/corp13$w.log 2>&1
bash $BUILD/heavy.sh make -C $R/llvm$BUILD llvm_vcsrevision_h >> $BUILD/755-scratch/corp13$w.log 2>&1
sed -i 's/ -std=c++23 / -std=gnu++23 /' $R/llvm$BUILD/compile_commands.json
echo "corpus13$w ready $(date +%T)" >> $T; done
