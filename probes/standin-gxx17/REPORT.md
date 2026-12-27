# Clang Basic into LLVM with GCC 13

The target is LLVM 19.1.7 (`cd708029e0b2869e80abe31ddb175f7c35361f90`)
on aarch64. The destination namespace already contains LLVM's declarations.
The migration uses the closed-world judged engine, g++ 13.3.0, GNU C++17
and libstdc++ 13. The tool revision is
`52449ac090a0127257677ab5ab3139e1b4a83ac4` with Kiln
`4b3c3cae9c1e3a91525dad8657591469e6f1cb53`.

## Result

Slip published [a 16-file patch](final.patch) moving **55 of 861 owned
units (6.4%)**. The remaining 806 stayed. All 104 readers passed the final
judgment. All 104 compiled with GCC 13 after applying the patch. The linked
BasicTests binary matched the baseline by test name and outcome, with
81 passes, three skips and zero failures. **Wrong by these checks: 0.**
The test and compile checks cover the BasicTests closure only.

The [result lines](migrate.log) give `stop_reason=refusal_free` and
`plan_state=complete`. The full [shard counts](count_accepted.txt) and
`summary.judge_rounds` give **14 judgments across seven plans**. The
short log counts one retained outer round and two judgments in the final
control cycle. Each plan had two judgments. The last judgment used
verification round `9223372036854775821`. The publication check found no
missing, rejected or unverified reader. Sixteen read-only includes were
skipped and unread by all observers, a coverage limit noted in the log.

### What stayed

The largest change came at plan 6. Input holds pinned 728 units, and
acceptance at the second judgment rose from 21 to 103 readers. Four more
file pins in plan 7 brought the final count to 104.

| Owned stayers by cause | Count |
|---|---:|
| Input pin | 728 |
| File pin | 37 |
| Dependent to primary (S7) | 17 |
| Primary to dependent (S7) | 16 |
| Finding pin | 3 |
| Diagnostic pin | 2 |
| Physical friend | 2 |
| Ownership merge pin | 1 |

The six hold groups cleared with zero returned keys. The 771 held keys,
stay-unit reasons and S6 pins have the same [class counts](stays.txt).
The denominator uses `sides.movers` plus `stayer_census.rows`. The final
stay set in the judgment table has 870 keys. Of these, 64 fall outside
the owned census (50 primary-to-dependent and 14 unnamed positional keys).
The declared kept list has 866 entries and is a separate count.

### Final readers

| Decided by the records alone (upper bound) | Accepted with equal undecided rows | Accepted only by the comparison | Held |
|---:|---:|---:|---:|
| 5 | 99 | 0 | 0 |

The five verified shards had zero findings and no waived rows. This is
an upper bound because this check relies on front-end certificates.
The other 99 had mismatch verdicts with no unwaived causes. No outside
compiler decided acceptance. The subsequent build tested the image
independently. There were no final refusal classes to exemplify.

Across those 99 readers, 139,588 `derived_indeterminate` findings had
equal pre- and post-image digests. Each occurrence is counted per reader.
The three largest sources were libstdc++ 13's `type_traits` (92,145),
`tuple` (16,572) and `bits/stl_pair.h` (7,068). In 98 readers these were
the only findings. In `DarwinSDKInfo.cpp` a removed and an added using
directive were also waived as `nomination/clear`. Its unit record still
lists `declarator_placement_unknown` and `rq_unemitted` as planning
reasons. Its verify shard and the publication check both accepted it.

### Comparison with clang commands

The [cause counts](refusals.txt) compare the eight judgments common to
the [archived clang runs](https://github.com/christopherfretz/slip/tree/3150ce3625b77d7708f4b0aa2b6d8223e67872d1/probes/standin-pin)
and this run. The clang runs used x86_64, clang 19, C++17, libstdc++ 14,
closed world and the same populated destination. A is Slip `4a14071977ad`
with Kiln `3c6aabacdcc8`. B is Slip `aa853d340cab` with Kiln `c8b9d3935437`.
Each column counts distinct readers per judgment and cause, using the
first diagnostic or each unwaived (rule, cause, kind) triple.

* **No new refusal class relative to B.** Every per-judgment count in
  those columns matched. At judgments 2, 4, 6 and 8, B had four verified
  and 17 accepted by outcome. GCC commands had five and 16 respectively.
* Against A, the only additional class was `r4` with cause
  `unaccounted substitution/unaccounted` and kind `alias`. It affected
  3 readers at judgment 2, 8 at judgment 3 and 21 at judgment 4. B also
  had this class, so it cannot be attributed to GCC alone.
* Neither reference ran past judgment 8. There is no matched reference
  here for the causes in judgments 9 through 14.

### Independent build and test

The [patch](final.patch) is 26,910 bytes, SHA-256
`a8e204ccb249b10c8b69a590e93caacc1817f8451ae10615eaba2b4c2bcdd04a`.
The verification used real copies of both trees.

```sh
mkdir "$PROOF"
cp -a "$ROOT/src" "$ROOT/build" "$PROOF/"
patch --batch --fuzz=0 -d "$PROOF" -p0 -i "$OUT/final.patch"
```

For each of the 104 commands, the build replaced the root with the copy,
removed the front-end-only `--gcc-install-dir` argument, deleted the
copied object and ran g++ 13 with `-std=gnu++17` in the copied working
directory. All objects were regenerated. After deleting the corresponding
copied outputs, the build replayed CMake's `link.txt` for clangSupport,
clangBasic, clangLex and BasicTests in that order. It listed and ran
BasicTests again and compared names and outcomes without timing fields.
The [proof results](proof.txt) match the reference. Compile, link and
tests used 90.43 CPU s and 23.87 s elapsed.

### Full-run resources

Elapsed time was 2,411.74 s. CPU time including the monitor and descendants
was 9,295.94 s (8,983.66 user and 312.28 system). Peak coordinating RSS
in the summary was 1,300,471,808 bytes. Across all 42 run records the
largest worker peak was 1,264,996,352 bytes at judgment 4. The largest
minute sample of combined process RSS was 3,687,980 KiB. Pool usage after
subtracting inactive file cache peaked at 10.05 GiB in the samples.
No out-of-memory kills occurred. No Slip processes remained and the
job server reported zero lost or excess slots.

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
