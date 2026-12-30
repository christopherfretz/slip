# Run D — unreviewed WP-986

**99 equal, 5 equal in core, 0 different, 0 unknown.** The compiler found
100 equal, 3 with string changes only and 1 differing. The move proposed
857/861 declarations and accepted 103/104 readers. One reader was refused,
none failed to parse. Exit 1 (`conflicts`), nothing published. There were
0 conflicts and 240 proof gaps, all roots. Wall 954.63 s, sampled pool
peak 13.38 GiB.

## Unreviewed comparison with Run C

The only change in the [104 reader verdicts](readers.tsv) from
[unreviewed Run C](../up-front-15/RESULT.md) was in `SourceManager.cpp`.
Its digest changed from unknown (`DestinationAmbiguous` on `operator==`)
to equal. All 3,995 live rows were equal. Records remained undecided
and the compiler still returned equal.

Every records verdict, differing-record count and compiler verdict matched
Run C. No reader accepted on a fully equal digest differed in compiled code.

| Records | Digest | Compiled equal | Strings only | Compiled differs | Total |
|---|---|---:|---:|---:|---:|
| Accept | Equal | 5 | 0 | 0 | 5 |
| Undecided | Equal | 94 | 0 | 0 | 94 |
| Undecided | Equal in core | 1 | 3 | 1 | 5 |
| Undecided | Different or unknown | 0 | 0 | 0 | 0 |
| Refuse | All | 0 | 0 | 0 | 0 |
| Total | All | 100 | 3 | 1 | 104 |

All 30 live core rows changed only `spelled_text`. None changed
`position` or `name_text`.

| Reader | Live core rows | Compiled comparison |
|---|---:|---|
| CharInfoTest.cpp | 16 | Strings only |
| DarwinSDKInfoTest.cpp | 7 | Strings only |
| DiagnosticTest.cpp | 1 | Strings only |
| SarifTest.cpp | 1 | Equal |
| SourceManagerTest.cpp | 5 | Differs |

## Unreviewed Run D — sole refusal

The compiler comparison refused `SourceManagerTest.cpp`. Records left it
undecided. The digest reported equal in core. The first compiled difference
was in `SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody()`,
outside the five core rows.

> the compiler emits something else: `adrp x25, :got:_ZTVN4llvm19TrivialModuleLoaderE` became `adrp x24, :got:_ZTVN4llvm19TrivialModuleLoaderE`

The first item in the list was `Removed: <using_directive clang>`. The
`digest_different` item read

> the outcome digest is equal in core: 5 live row(s) are not equal, first function `(anonymous namespace)::SourceManagerTest_isBeforeInTranslationUnit_Test::TestBody()` equal in core but for spelled_text

All 240 gap IDs matched Run C. The proposed steps file was empty. There
was no published image to apply, build, link or test.

## Unreviewed Run D — measurement

Slip `ce2f779453d1c72caafcfb8af516a1e7b1bb16d4` with Kiln
`6aade788819d7e9e2cf45f2f580e92d12b118a01`. One release build and one
pass with a fresh target, store and compiler cache. AArch64, g++ 13.3.0,
GNU++23, Clang Basic into the full LLVM destination, closed world, judged
control, four declared stays, four job slots and a 9 GiB budget. The command
matched Run C after accounting for work directories, including
`--outcome-digest first --cross-check-compiled`. The database, compiler
wrapper, stays and owned input snapshots matched byte for byte.

The table uses judgment 2 of plan 1. The records and digest counts match
the run summary. The compiler split uses retained assembly from this run
and its matching source and verify symbol maps. The three strings-only
readers account for 284 accepted text changes. The digest decided 99
readers, and the compiler decided 2 with equal rows and 2 with differing
rows. CPU 3,692.49 s including children. Pool memory was sampled once per
minute as current usage less inactive file pages.
