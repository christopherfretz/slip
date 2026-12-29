# Run C — unreviewed PR 593 against main

**Unreviewed PR 593** gave 98 equal, 5 equal in core, 0 different and
1 unknown. All 12 readers with a different digest on [main in Run B](../up-front-14/digest/RESULT.md)
now read equal. All 44 repeated using-declarations cleared the collision
check. The records decision and the compiled comparison stayed the same
for each of the [104 readers](readers.tsv).

## Unreviewed PR 593 — three comparisons

| Records | Digest | Compiled equal | Strings only | Compiled differs | Total |
|---|---|---:|---:|---:|---:|
| Accept | Equal | 5 | 0 | 0 | 5 |
| Undecided | Equal | 93 | 0 | 0 | 93 |
| Undecided | Equal in core | 1 | 3 | 1 | 5 |
| Undecided | Different | 0 | 0 | 0 | 0 |
| Undecided | Unknown | 1 | 0 | 0 | 1 |
| Refuse | All | 0 | 0 | 0 | 0 |
| Total | All | 100 | 3 | 1 | 104 |

Each core row differed only in `spelled_text`. The 3 strings-only readers
were `CharInfoTest.cpp` (16 core rows), `DarwinSDKInfoTest.cpp` (7) and
`DiagnosticTest.cpp` (1). Together they had 284 changed texts.
`SarifTest.cpp` (1 core row) compiled equal. `SourceManagerTest.cpp`
(5 core rows) had the same compiled difference as before, an `adrp`
using x24 in place of x25 for the `TrivialModuleLoader` vtable. The body
with the register change was outside the five core rows.

## Unreviewed PR 593 — former unknowns

Of the 44 readers with `DestinationCollision Redundant` for `operator~`
in Run B, 43 read equal and 1 read equal in core (`SourceManagerTest.cpp`).
None read different or unknown. The other 12 former unknowns yielded 10 equal,
1 equal in core (`SarifTest.cpp`) and 1 unknown.

Only `SourceManager.cpp` remained unknown. Its compiler comparison was
equal. The complete reason was

> source: the front end refuses the move of the plan: DestinationAmbiguous: `clang::operator==` and `llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)`

No reader reported changed declaration order, `UndecidedQualifier`,
`OneEntity`, `Clash`, `RefersToUnkeyable(Unsupported)` or
`NotCovered(type as written)` as the reason for an unknown unit.

## Unreviewed PR 593 — the 12 former differences

| Reader | Main differing rows | Unreviewed digest | Remaining differing, added or removed live rows |
|---|---:|---|---:|
| DependencyDirectivesScanner.cpp | 91 | Equal | 0 |
| HeaderSearch.cpp | 432 | Equal | 0 |
| IdentifierTable.cpp | 21 | Equal | 0 |
| InitHeaderSearch.cpp | 136 | Equal | 0 |
| MacroArgs.cpp | 47 | Equal | 0 |
| MacroInfo.cpp | 40 | Equal | 0 |
| PPCaching.cpp | 93 | Equal | 0 |
| PreprocessorLexer.cpp | 35 | Equal | 0 |
| ProfileList.cpp | 86 | Equal | 0 |
| SanitizerSpecialCaseList.cpp | 6 | Equal | 0 |
| TokenConcatenation.cpp | 40 | Equal | 0 |
| TokenLexer.cpp | 101 | Equal | 0 |

No previously differing name still differs in `SanitizerSpecialCaseList.cpp`
(0 of 6) or `IdentifierTable.cpp` (0 of 21). All 12 readers compiled equal.
There was no surviving row to compare with the stream diagnostic.
This measurement does not isolate which change cleared each difference.

## Unreviewed PR 593 — controls and publication

Slip `94322eb817c0723e783d34d2fb0be1910ae72d9a`, Kiln
`d5ca117e87da0a1ce4b70e13f62d048c5bcdfb44`. The branch changes Slip's
digest handling as well as its front-end pin. The release target, store
and compiler cache were fresh. The database, owned inputs, four declared
stays and flags matched Run B. GNU++23, g++ 13.3.0, AArch64, Clang Basic
into full LLVM, closed world, judged control, `--outcome-digest first`
and `--cross-check-compiled`, four slots and a 9 GiB budget.

The table uses the second judgment of plan 1. The records tally matches
the summary's digest table. The compiler split uses the retained assembly
and the corresponding symbol maps from the source and verify shards.
The comparison with Run B uses its saved reader results and digest rows.

857/861 proposed, 103/104 accepted, 1 refused, 0 unparsed. The digest
decided 98. The compiler decided 2 with equal rows and 3 with differing
rows. Exit 1, no publication. Only `SourceManagerTest.cpp` was refused.
There were 0 conflicts and 240 proof gaps, all roots. The runs share 239
gap IDs. The remaining item changed from `digest_unknown` to
`digest_different`, the item kind for the five core rows in this reader.
Wall 962.72 s, CPU 3722.82 s including children, sampled pool peak 12.44 GiB.
