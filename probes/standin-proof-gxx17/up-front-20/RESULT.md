main 35787846225a487ac4056125114448e31564c85e; Kiln 60cbf58e9be4cb9ad4a82b07219b06ce325ab222; gnu++23, g++ 13.3 / libstdc++ 13, full destination, closed world, --outcome-digest only, no compiler asked; declared steps: 4 stays, 0 renames, 0 waivers; proposed 857 of 861; readers accepted 104 of 104; published y; records x digest (equal / equal in core / different / unknown): accepted 5/0/0/0, undecided 94/5/0/0, refused 0/0/0/0; decided by the records alone 0, by the digest 104 (of them over the records 3, by the stringized-text rule 5 readers / 30 rows), by a compiler 0; name_text 0 readers / 0 rows; conflicts 0, gaps 0 (0 roots); wall 871.57 s, peak memory 8.74 GiB; 2 judgments

Moved 857 of 861 owned declarations. Built 104/104 units, linked BasicTests,
passed 81 of 84 tests, skipped 3, failed 0. The test list and every outcome
matched the unmoved baseline.

differs from up-front-19 in: Slip and Kiln revisions, wall time (884.49 → 871.57 s), CPU time (3,446.38 → 3,393.73 s), sampled pool peak (11.50 → 8.74 GiB). All decisions, patch bytes, build, link and test results matched.

## Decision

Exit 0, `refusal_free`, one round with two judgments. The steps file
kept `clang::TargetOptions`, `clang::isASCII(char)`, `clang::isDigit`
and `clang::isHexDigit`. All four stays were honored.

The digest accepted 99 equal readers and 5 equal in core for `spelled_text`.
The three readers accepted over the records are included in those five.
The counts of `refused_over_records` and `records_accept_digest_unknown`
were both zero. The decision used no compiler comparison or spelling query.

| Reader | Stringized text rows | Overruled record rows |
|---|---:|---:|
| CharInfoTest.cpp | 16 | 0 |
| DarwinSDKInfoTest.cpp | 7 | 0 |
| DiagnosticTest.cpp | 1 | 150 |
| SarifTest.cpp | 1 | 141 |
| SourceManagerTest.cpp | 5 | 234 |

All 104 final records verdicts, differing-record counts and stored outcome
digests matched [Run E2](../up-front-19/RESULT.md).

## Published image

Patch SHA-256 `ce9afcfd025621aa0ce0eefd2dc86588b54c001d24b7ceb2213bebd6343d7ddd`.
Applying it with zero fuzz to a separate copy changed 260 files. All 265
files in the final overlay matched the patched copy byte for byte. The
318 original owned files retained their contents and modification times.

Each reader was recompiled with its GNU++23 command under g++ 13.3,
omitting the front-end-only GCC installation hint. The recorded link
commands rebuilt the clangSupport, clangBasic and clangLex archives and
linked BasicTests. Both trees skipped the same three tests.

- `SarifDocumentWriterTest.addingResultsWillCrashIfThereIsNoRun`
- `SarifDocumentWriterTest.settingInvalidRankWillCrash`
- `SarifDocumentWriterTest.creatingResultWithDisabledRuleWillCrash`

## Measurement

Clang Basic into LLVM on main, with a fresh release build and store.
The recorded command matched E2 after substituting the new work
directories. The database, steps, compiler wrapper, four slots, 9 GiB
budget and owned inputs matched. Judgment used 3,393.73 CPU seconds
including children. The peak is the largest one-minute sample of shared
pool usage less inactive file pages. Timing and memory exclude the
subsequent build and tests.
