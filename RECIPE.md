# How the run was made

`SRC` is the folder of LLVM 19.1.7 (commit cd708029e0b2869e80abe31ddb175f7c35361f90), `BUILD` its build folder. Both lie in one folder, `ROOT`.

**Level.** The front end follows clang 22 (`-fclang-compat` level 22) in the whole run: the commands name `g++-13` / `gcc-13` and none has an `-fclang-compat=` word. Level 19 was not run.

## 1. Source and configuration

`three-headers.patch` goes on the source (`patch -p1` in `SRC`). Then:

```
mkdir -p BUILD/.cmake/api/v1/query && touch BUILD/.cmake/api/v1/query/codemodel-v2
cmake -S SRC/llvm -B BUILD -G 'Unix Makefiles' -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_C_COMPILER=/usr/bin/gcc-13 -DCMAKE_CXX_COMPILER=/usr/bin/g++-13 -DCMAKE_CXX_STANDARD=23 \
  -DCMAKE_EXPORT_COMPILE_COMMANDS=ON '-DLLVM_TARGETS_TO_BUILD=X86;AArch64' -DLLVM_INCLUDE_TESTS=ON \
  -DLLVM_INCLUDE_BENCHMARKS=OFF -DLLVM_INCLUDE_EXAMPLES=OFF -DLLVM_ENABLE_ZLIB=OFF -DLLVM_ENABLE_ZSTD=OFF \
  -DLLVM_ENABLE_LIBXML2=OFF -DLLVM_ENABLE_LIBEDIT=OFF -DLLVM_ENABLE_LIBPFM=OFF
make -C BUILD llvm_vcsrevision_h
sed -i 's/ -std=c++23 / -std=gnu++23 /' BUILD/compile_commands.json
```

The TableGen headers of `BUILD/include` came from another build folder of the same commit (`cargo xtask corpus configure llvm`: C++17, clang 19). `make -C BUILD intrinsics_gen ARMTargetParserTableGen AArch64TargetParserTableGen RISCVTargetParserTableGen` should make the ones this closure reads; that was not tried.

## 2. The 409 commands

`python3 cut-commands.py BUILD closure.json`: the commands of all sources of the targets `SupportTests` and `LLVMCore` and of everything they depend on. Each gets `--gcc-install-dir=/usr/lib/gcc/x86_64-linux-gnu/13` as its first word after the compiler (a bare `g++-13` made the front end read libstdc++ 14 on this machine) and loses `-fno-lifetime-dse`, which `slip` does not know. 396 are C++ at gnu++23, 9 are C, 4 are assembler.

## 3. The run

`slip` is the release build of the tree named in `README.md`. `W/g++-13` and `W/gcc-13` are `compiler-wrapper.sh`: `slip` compiles source and image with the two words put back as the build has them.

```
SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none slip migrate run --db closure.json --from llvm --to mason \
  --store STORE --max-rounds 12 --patch final.patch --vfs vfs.json --declared declared.decl --rounds-dir rounds \
  --summary summary.json --relative-to ROOT --closed-world --placement-assumptions \
  $(cat sides.txt) \
  --compiler /usr/bin/g++-13=W/g++-13 --compiler /usr/bin/gcc-13=W/gcc-13 \
  --judged-control --judge-rounds 40 -j 40
```

`sides.txt` holds the 83 folders and files with their side; replace `SRC` and `BUILD` in it by the real paths. The store was new.
