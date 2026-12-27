# Clang Basic into LLVM with GCC 13

The target is LLVM 19.1.7 (`cd708029e0b2869e80abe31ddb175f7c35361f90`)
on aarch64. The destination namespace already contains LLVM's declarations.
The migration uses the closed-world judged engine, g++ 13.3.0, GNU C++17
and libstdc++ 13. The tool revision is
`52449ac090a0127257677ab5ab3139e1b4a83ac4` with Kiln
`4b3c3cae9c1e3a91525dad8657591469e6f1cb53`.

## Compiled comparison tests

These tests use a separate checkout of `work/wp-852-compiler-rows`,
`17bc3427721e1cf529b24dc001dafedb47a96b74`, with Kiln
`67e0dfad13bc271bf6a61fa66d3ef76cde30a7f9`. Each command used
a build-only invocation first, then ran with output capture disabled.

```sh
cargo test -p slip_cli --lib -- emitted --nocapture
cargo test -p slip_cli --test migrate_run -- emitted --nocapture
cargo test -p slip_cli --test migrate_run -- wp713 --nocapture
```

The unit filter passed 70 tests. The integration filters passed 57 and 54
respectively, with no failures or ignored tests. They share 53 tests,
covering 58 distinct integration tests.
See [result lines and CPU times](comparison.txt). Timings include each
invocation's build work, so later filters benefit from earlier builds.

Both GCC 13 and 14 ran. No test reported a missing compiler or an
architecture exclusion. One test, `wp713_known_loss_stack_slots_in_the_order_of_names`,
skipped the assertions for a known code-generation difference in all six
combinations of GCC 13 and 14 with C++17, C++20 and C++23. Its probe compiled
both spellings with `-O2 -fPIC -S` and found identical assembly after
normalizing namespace names on this target. Both filters ran that probe.
These tests exercise compiled comparison on aarch64, independently of
whether the Clang Basic migration publishes.

## Reference build

The source tree was an unmodified copy of the release tag. The build and
sources share a directory called `ROOT` here.

```sh
cmake -S "$ROOT/src/llvm" -B "$ROOT/build" \
  -G "Unix Makefiles" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_CXX_STANDARD=17 \
  -DCMAKE_C_COMPILER=gcc-13 \
  -DCMAKE_CXX_COMPILER=g++-13 \
  -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
  -DLLVM_ENABLE_PROJECTS=clang \
  -DLLVM_TARGETS_TO_BUILD="X86;AArch64" \
  -DLLVM_INCLUDE_TESTS=ON \
  -DLLVM_INCLUDE_BENCHMARKS=OFF \
  -DLLVM_INCLUDE_EXAMPLES=OFF \
  -DLLVM_ENABLE_ZLIB=OFF \
  -DLLVM_ENABLE_ZSTD=OFF \
  -DLLVM_ENABLE_LIBXML2=OFF \
  -DLLVM_ENABLE_LIBEDIT=OFF \
  -DLLVM_ENABLE_LIBPFM=OFF
make -C "$ROOT/build" --output-sync=target BasicTests
BIN="$ROOT/build/tools/clang/unittests/Basic/BasicTests"
"$BIN" --gtest_list_tests
"$BIN"
```

The unmodified CMake build used `-std=c++17`. It compiled 1,124 objects
in 146.36 s elapsed (1,586.33 CPU s). BasicTests listed 84 tests.
81 passed, none failed and three release-mode death tests skipped.

The make log's object paths select the compilation database entries.
Excluding the 999 non-Clang units and 21 TableGen units leaves 104 Clang
commands. Running the original commands with `-M` instead of compiling
identified 283 files under `src/clang` and 35 under `build/tools/clang`.
None of the 999 non-Clang dependency lists included those files.
No selected command used modules or a precompiled header.

For Slip, all 104 commands replace `-std=c++17` with `-std=gnu++17`
and insert `--gcc-install-dir=/usr/lib/gcc/aarch64-linux-gnu/13`
directly after `g++-13`. The front end accepted `-fno-lifetime-dse`.
A separate probe using the first command and `<version>` instantiated
an undefined template with `_GLIBCXX_RELEASE` and `__GLIBCXX__`.
GCC and Kiln both diagnosed `front_end_reads<13, 20250514>`. The
front end used clang compatibility level 22.

## Parse census

The release binary parsed all 104 commands with no exclusions, diagnostics,
rejections, worker crashes or failures. This leaves the entire database for
migration. The census used a fresh store and took 140.62 CPU s, 35.52 s
elapsed. See [parse results](parse.txt).

```sh
cargo build --release -p slip_cli --bin slip
SLIP_HARNESS=1 slip parse --db "$WORK/compile_commands.json" --store "$WORK/census-store" -j 4
```
