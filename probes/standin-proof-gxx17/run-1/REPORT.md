# Run 1

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e53a61659e2d372b467e7b94ac0325496fdfdfbc, Kiln 67e0dfad13bc271bf6a61fa66d3ef76cde30a7f9
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge only: WITHOUT main (no front-end pin 4b3c3cae9c1e, no stays derived from the ledger, no #520) and WITHOUT the second round of WP-862. A command that no edit reaches can keep the old symbol.

## Judgment records

[Completed judgments](judgments.json) records the preliminary verify
verdicts. For each judgment I counted each reader with an OK outcome
and either a verified verdict or a mismatch with no unwaived causes.
The compiler comparison can still refuse such a reader. The group counts
describe distinct readers in the ladder's refutations. Issues with no
reader are separate.

The [smoke command](../REPORT.md#commands) ran again in a fresh output
directory and store with `--judge-rounds 40`. The first judgment used
5.16 GiB of shared pool memory at completion. The largest one-minute
sample through that judgment was 5.35 GiB. GCC received 24 invocations
with `-S` for eight distinct source files by then. Counts of invocations
are cumulative and include compiler probes. Wall intervals start at
launch or at the preceding judgment's round file.

## Publication

Slip published [a 13-file patch](final.patch) moving **53 of 861 owned
units** (6.2%). The run ended `refusal_free` with a complete plan. The
patch has 14,265 bytes, SHA-256
`79ff262ca50bb6e5782d96139966a662b34f885149ac17dc104e4e8a36ad7fcc`.
There were 14 judgments across seven plans. [The short log](migrate.log)
counts one retained outer round and two judgments in its last cycle.
The round files record all seven map rounds and the [summary
extract](result.json) gives the full judgment count.

The [main reference](https://github.com/christopherfretz/slip/blob/15f4ae08c8427cc42f09acc651fc77a413f97165/probes/standin-gxx17/REPORT.md)
moved 55 of 861 on this database with Slip `52449ac090a0` and Kiln
`4b3c3cae9c1e`. Several changes separate the tools. These totals alone
cannot isolate the effect of the compiler comparison.

| Cause of staying | Run 1 | Main reference |
|---|---:|---:|
| Inputs | 723 | 728 |
| File | 37 | 37 |
| S7 (17 dependent to primary, 16 primary to dependent) | 33 | 33 |
| Reach | 6 | 0 |
| Finding | 3 | 3 |
| Diagnostic | 3 | 2 |
| Physical friend | 2 | 2 |
| Emitted | 1 | 0 |
| Ownership merge | 0 | 1 |
| **Total** | **808** | **806** |

The 773 S6 keys in the owned stayer census exactly match the final
ladder pins. I used each pin's reason and each other stayer's rule.

## Final readers

| Counting method | Decided by the records alone (upper bound) | Accepted with equal undecided rows | Accepted only by the comparison | Held |
|---|---:|---:|---:|---:|
| [All reader shards](readers.tsv), as for the main reference | 5 | 99 | 0 | 0 |
| Summary `emitted_readers` | 100 | 4 | 0 | 0 |

Every shard had an OK outcome. Five verified with no findings. The other
99 had no unwaived causes and only equal `derived_indeterminate` rows.
Across 139,588 such occurrences, the leading headers were `type_traits`
(92,145), `tuple` (16,572) and `bits/stl_pair.h` (7,068). The first
column is an upper bound because it relies on front-end certificates.

GCC compared seven readers and found all seven equal. Three verified
and four had 783 equal undecided rows. Of 97 readers with no changed
file, two verified and 95 had equal undecided rows. The summary counts
those 95 in the first column. At this revision
`migration_with_undecided_rows` filters out base readers in
`crates/slip_verify/src/run/migration.rs`.

No reader needed a pair by order or a differing row released by the
compiler. The final pair count and all four cumulative refusal-rule
counts were zero. `named_not_in_text` was 1,678, down from 3,200 at
smoke. It held zero readers in either case. Both earlier changed-string
refusals (`CharInfoTest.cpp` and `DarwinSDKInfoTest.cpp`) finished
unchanged. There were no final holds to exemplify.

## Build and tests

The [test comparison](proof.txt) found **zero wrong results** in this
closure. All 104 objects compiled, all three archives were recreated,
and BasicTests linked. Its test list matched exactly and every individual
outcome matched, with 81 passes, three skips and no failures. The known
old-symbol risk did not produce a link or test failure here. The log
notes 16 skipped read-only includes that no observer read.

```bash
mkdir "$PROOF"
tm_build cp -a "$ROOT/src" "$ROOT/build" "$PROOF/"
tm_build patch --batch --fuzz=0 -d "$PROOF" -p0 -i "$OUT/final.patch"
tm_fixed 4 python3 "$SCRIPTS/prove.py"
```

The proof driver replaced the original root in the compile database with
the copy and removed only the front-end GCC installation selector. It
deleted each copied object before running its g++ command in the copied
working directory and checked that the object was recreated. It deleted
each output before replaying the CMake link.txt commands for clangSupport,
clangBasic, clangLex and BasicTests in that order. It ran BasicTests
with `--gtest_list_tests` and then without arguments, comparing by name.

## Cost of migration

Wall time was 2,480.24 seconds, including 8.410 seconds (0.34%) in
the compiler comparison. CPU time was 9,552.96 seconds, including
18.01 compiler seconds. These exclude the independent rebuild.
Peak coordinator RSS was 1,477 MiB and the largest worker recorded
1,205 MiB. One-second samples found at most 321 MiB in a single
compiler and 772 MiB across compilers together. Shared pool use peaked
at 10.05 GiB in minute samples after subtracting inactive file pages.
No OOM kill, leftover Slip or compiler process, excess slot or lost
slot was observed.
