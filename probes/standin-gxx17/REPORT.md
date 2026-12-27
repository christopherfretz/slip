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

## Closed-world migration into the populated LLVM namespace

The migration starts from an empty store, using the same database and
release binary as the parse census. `OWNED_FLAGS` consists of 318 separate
`--owned` file arguments, one per path from the dependency lists above,
including the generated Clang files. No directory is declared owned.
Generated Clang files take precedence over the read-only build directory.
The policy contains the single line `moves clang::PreprocessedEntity`.

```sh
export SLIP_HARNESS=1 SLIP_REQUAL_CENSUS=1 SLIP_MUT_ADL=none
slip migrate run --db "$WORK/compile_commands.json" --from clang --to llvm \
  --closed-world --placement-assumptions --judged-control \
  --judge-rounds 40 --max-rounds 12 \
  --policy "$WORK/moves-preprocessed-entity.policy" --relative-to "$ROOT" \
  "${OWNED_FLAGS[@]}" --readonly "$ROOT/src/llvm" \
  --readonly "$ROOT/src/third-party" --readonly "$ROOT/build" \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" \
  --declared "$OUT/declared" --rounds-dir "$OUT/rounds" \
  --summary "$OUT/summary.json" -j 4 --memory 9G
```

The first run allows 40 judgments and 12 planning rounds. A monitor samples
process RSS and shared pool usage every minute. Its stop condition is
pool usage above 15 GiB, including cache. The 9 GiB worker budget is
separate from this pool-wide limit.

[First run, completed judgments](first-judgments.txt) are counted from each reader's
verify shard. Acceptance requires an OK outcome and either a verified
verdict or a mismatch with no unwaived causes (`vbo`). The rejected count
includes unverified verdicts. Refused is rejected plus not parsed.
Stays count distinct stay keys in the plan's explanation, excluding
separate reach-loss and incomplete-use diagnostics. The first five
counts agree with the declared plans' kept counts.

At judgments 2, 4, 6 and 8, 21 of 104 readers were accepted each time
(5 verified, 16 by outcome). This matches the earlier clang 19 command
run with Kiln `c8b9d3935437` at these judgments. Both runs had 0, 3,
34 and 79 stays in the first four plans. These are intermediate results.

### First run stopped during judgment 11

The shared pool reached 16,109,502,464 bytes, just over 15 GiB. This
included 5,412,704,256 bytes of inactive file cache. Subtracting it gives
10,696,798,208 bytes (9.96 GiB) used. The monitor sent SIGTERM to the
coordinating process. [The signal log](migrate.log) records worker
cleanup. No Slip processes remained and the job server reported zero
lost or excess slots. No out-of-memory kill occurred.

This left 10 completed judgments across five plans. A sixth plan was
declared, but only one of its 104 verification shards was present.
There was no final summary, stop reason from the engine or published patch.
A final moved fraction and a post-migration build cannot be reported
for this attempt.

* Elapsed time was 1,740.44 s. CPU time including the monitor and
  descendants was 6,705.29 s (6,492.55 user and 212.74 system).
* Coordinating process high-water RSS was 1,303,924 KiB. The largest
  recorded worker peak was 1,268,682,752 bytes in judgment 4, from the
  job records. The largest sampled sum of process RSS was 3,300,580 KiB.
* [Minute samples](first-memory.tsv) bracket the [cumulative high-water
  mark at each judgment](first-judgment-memory.tsv). The latter uses the
  write time of each completed judgment and the preceding and following
  samples. The bounds can differ because this run only sampled once a minute.

Judgment 10 refused 83 readers. The first errors in 69 readers were in
`OpenCLOptions.h:123` (36), `SourceManager.h:1232` (31),
`TokenKinds.def:300` (1) and `gtest.h:1379` (1). The remaining 14 had
changed rows. Five had only changed rows, seven also had additions and
removals, and two had all three plus unaccounted partial matches.
Plan 5 had 39 pins (33 file, 3 finding, 2 diagnostic, 1 ownership merge).
Its 80 stay explanations comprised 39 S6 pins, 39 S7 stays and two
physical friend stays.

### Full run with cache excluded from the stop condition

The full run uses the same commands and a new empty store because
judgment 11 was interrupted. The monitor subtracts inactive file cache
from the pool total before testing usage. It sends SIGTERM after two
consecutive minute samples above 14 GiB used or a new out-of-memory kill
in the pool. It also records the coordinating process's cumulative
high-water RSS when each judgment file appears.

The first ten [judgment rows](judgments.txt) match the first run exactly.
The [minute samples](memory.tsv) show both the raw pool count and usage
after subtracting inactive file cache. The [high-water marks](judgment-memory.tsv)
are cumulative RSS in KiB for the coordinating process, read when each
judgment file was detected by a one-second poll.
