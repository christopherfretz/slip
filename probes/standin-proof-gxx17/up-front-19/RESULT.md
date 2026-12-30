UNREVIEWED run E2: merge 26eb61c85c0ff0667cfe7e80719f633703a87b21 Kiln 6aade788819d7e9e2cf45f2f580e92d12b118a01; gnu++23, g++ 13.3 / libstdc++ 13, full destination, closed world, --outcome-digest only, no compiler asked; proposed 857 of 861; readers accepted 104 of 104; published y; records x digest (equal / equal in core / different / unknown): accepted 5/0/0/0, undecided 94/5/0/0, refused 0/0/0/0; decided by the records alone 0, by the digest 104 (of them over the records 3, by the stringized-text rule 5 readers / 30 rows), by a compiler 0; name_text 0 readers / 0 rows; conflicts 0, gaps 0 (0 roots); wall 884.49 s, peak memory 11.50 GiB; 2 judgments

UNREVIEWED E2 — Moved 857 of 861 owned declarations. Built 104/104 units, linked BasicTests, passed 81 of 84 tests, skipped 3, failed 0. The test list and each outcome matched the unmoved baseline.

## UNREVIEWED E2 — decision

UNREVIEWED — Exit 0, `refusal_free`, one round with two judgments. Four declared stays account for all remaining declarations. No spelling query or compiled comparison ran during judgment.

UNREVIEWED — The summary reports `decided_by_records = 99` and `decided_by_digest = 99` for the same 99 equal readers. No reader relied solely on records. Five additional readers were accepted by the stringized-text rule. Three of those five also count in `decided_by_digest_over_records = 3`. The other two remain in `not_decided = 2`. The final `front_end_reading_only` count is 104.

UNREVIEWED — `accepted_spelled_text` lists five readers and 30 rows. The summary omits `waived_name_text`. No name text was waived and `digest_unknown_reasons` is empty.

UNREVIEWED — All final records verdicts, differing-record counts and stored outcome digests matched [Run E](../up-front-17/RESULT.md). The three readers E refused are the three with entries in `overruled_records` below. Each was undecided in the records × digest table and equal in core.

UNREVIEWED — `CharInfoTest.cpp` had 16 stringized text rows and 0 entries in `overruled_records` for this reader.

UNREVIEWED — `DarwinSDKInfoTest.cpp` had 7 stringized text rows and 0 entries in `overruled_records` for this reader.

UNREVIEWED — `DiagnosticTest.cpp` had 1 stringized text row and 150 entries in `overruled_records` for this reader.

UNREVIEWED — `SarifTest.cpp` had 1 stringized text row and 141 entries in `overruled_records` for this reader.

UNREVIEWED — `SourceManagerTest.cpp` had 5 stringized text rows and 234 entries in `overruled_records` for this reader.

## UNREVIEWED E2 — published image

UNREVIEWED — Patch SHA-256 `ce9afcfd025621aa0ce0eefd2dc86588b54c001d24b7ceb2213bebd6343d7ddd`. Applied with zero fuzz to a separate copy of source and build files. The patch changed 260 files. All 265 files listed by the final overlay matched byte for byte. The original 318 owned files retained their contents and modification times.

UNREVIEWED — Recompiled every reader with its GNU++23 command under g++ 13.3, omitting the front-end-only GCC installation hint. Rebuilt the clangSupport, clangBasic and clangLex archives and linked BasicTests with the recorded link commands. The same three tests were skipped in both trees.

UNREVIEWED — Skipped `SarifDocumentWriterTest.addingResultsWillCrashIfThereIsNoRun`.

UNREVIEWED — Skipped `SarifDocumentWriterTest.settingInvalidRankWillCrash`.

UNREVIEWED — Skipped `SarifDocumentWriterTest.creatingResultWithDisabledRuleWillCrash`.

## UNREVIEWED E2 — tool and measurement

UNREVIEWED — Local merge of `d2a7833188c3a65d43027ce296c195cdb47cde15` and `0e0e4f75c617f6f339374a14afecf1268e6283a3`, tree `bec68619b42077601d20da2527e229abac0d1e69`. The only conflict was the module list in `outcome_digest.rs`. All four test modules were retained.

UNREVIEWED — Clang Basic into LLVM, same recorded command and inputs as E apart from work directories. Fresh release build and store, four slots and 9 GiB budget. Judgment CPU time including children was 3,446.38 s. The peak is the largest one-minute sample of pool usage less inactive file pages. Measurements exclude the subsequent build and tests.

UNREVIEWED — [Small programs and all reported unknown reasons](unknown-programs.md).
