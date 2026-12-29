# Run B — outcome digest with the compiled cross-check

**33 equal, 3 equal in core, 12 different, 56 unknown.** The compiler found
100 equal, 3 with string changes only and 1 differing. Records accepted 5,
left 99 undecided and refused none. All 5 accepted by records had equal
digests. Neither requested disagreement occurred.

[All 104 readers](readers.tsv) include the reason, the live core row counts by
component and the comparison class. In the table, the first two compiler
columns split accepted comparisons by whether verify had any differing rows.
Strings are a subset of the accepted comparisons. The last three columns
describe the assembly comparison independently of those records.

| Records | Digest | Equal rows | Differing rows | Refused | Assembly equal | Strings only | Differs |
|---|---|---:|---:|---:|---:|---:|---:|
| Accept | Equal | 5 | 0 | 0 | 5 | 0 | 0 |
| Undecided | Equal | 11 | 17 | 0 | 28 | 0 | 0 |
| Undecided | Core, spelled_text | 2 | 1 | 0 | 0 | 3 | 0 |
| Undecided | Different | 1 | 11 | 0 | 12 | 0 | 0 |
| Undecided | Unknown | 2 | 53 | 1 | 55 | 0 | 1 |
| Refuse | All | 0 | 0 | 0 | 0 | 0 | 0 |
| Total | All | 21 | 82 | 1 | 100 | 3 | 1 |

All three core results had only `spelled_text`. The counts of live core
rows and changed texts were 16 and 242 in `CharInfoTest.cpp`, 7 and 40 in
`DarwinSDKInfoTest.cpp`, and 1 and 2 in `DiagnosticTest.cpp`. None changed
`position` or `name_text`.

## Why 56 were unknown

**44 readers, one repeated using-declaration.** The full reason for
`LoongArch.cpp` and each of the other 43 was

> source: the front end refuses the move of the plan: DestinationCollision Redundant: `clang::operator~` and `llvm::operator~`

This was the only reason in 44 of 44. No row was returned for them. Each
verify shard lists both headers below. Both using-declarations introduce
the same function template.

- `clang/include/clang/Basic/BitmaskEnum.h:21` invokes
  `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` in `clang`.
- `llvm/include/llvm/ADT/BitmaskEnum.h:189` invokes it in `llvm`.
  Lines 83–84 of that header expand the first declaration to
  `using ::llvm::BitmaskEnumDetail::operator~;`. Lines 145–146 define
  `constexpr E operator~(E Val)` with the `is_bitmask_enum<E>` constraint.

**One reader, DestinationAmbiguous.** `SourceManager.cpp` returned
`source: the front end refuses the move of the plan: DestinationAmbiguous`.
There is no row or place in this result. The [earlier diagnostic](../../up-front-11/RESULT.md#why-the-sourcemanagercpp-move-was-refused)
identified an incoming `operator==` template at
`clang/include/clang/Basic/CustomizableOptional.h:111` and the hidden friend
at `llvm/include/llvm/ADT/DenseMap.h:1292` for a map using the local
`Entry` at `clang/lib/Basic/SourceManager.cpp:2074,2078`. Those constructs
are present here. This run does not identify the candidates independently.

**Eleven readers, 14 unknown live rows.** [Full row names, source locations
and constructs](unknown-rows.tsv) come from the digest's source offsets.

- Seven with only `RefersToUnkeyable(Unsupported)`. The constructor
  `clang::SrcMgr::SLocEntry::SLocEntry()` at
  `clang/include/clang/Basic/SourceManager.h:492` occurs in `Diagnostic.cpp`,
  `PreprocessingRecord.cpp`, `Sarif.cpp`, `ScratchBuffer.cpp`,
  `SourceLocation.cpp` and `SourceMgrAdapter.cpp`. The seventh,
  `FileManager.cpp`, has `hash_combine_recursive_helper::combine_data<unsigned long>`
  at `llvm/include/llvm/ADT/Hashing.h:507`.
- Three with only `NotCovered(type as written)`. In libstdc++ 13,
  `DarwinSDKInfo.cpp` and `ObjCRuntime.cpp` have the tuple comparison
  `operator<=>` at `tuple:1952`. `SarifTest.cpp` has two `std::apply`
  instantiations at `tuple:2308`. It also has one core row.
- One with both. `TargetID.cpp` has the two `SmallSetIterator` constructors
  at `llvm/include/llvm/ADT/SmallSet.h:52,54` for the first reason and
  piecewise construction of `std::pair<const llvm::StringRef, bool>` at
  `tuple:2253` for the second.

There were zero unit unknowns for order of declarations changed,
`UndecidedQualifier`, `OneEntity` or `Clash`. Three units judged different
also had one `RefersToUnkeyable(Unsupported)` row each on the same
`SLocEntry` constructor. They were `MacroInfo.cpp`, `PreprocessorLexer.cpp`
and `TokenLexer.cpp`. The summary includes these in the reason totals.

## Twelve different digests

All twelve compiled equal. There were 1,128 different live rows, zero added
and zero removed. [The first five rows per reader](different.tsv) give
the full names in stored order, exact totals, positions, compiler class and
record overlap. Only `SanitizerSpecialCaseList.cpp` had equal records among
the twelve. The other eleven had differing rows.

No exact function name among the 489 listed differences matched a verify
finding or differing record in its reader. A template can have a different
name from its specialization. Checking source file and line as well found
one shared definition, `SmallVectorTemplateCommon::isSmall() const` at
`llvm/include/llvm/ADT/SmallVector.h:157`. It accounts for eight listed
specializations across `DependencyDirectivesScanner.cpp` (2), `MacroInfo.cpp`
(3), `PreprocessorLexer.cpp` (2) and `TokenLexer.cpp` (1). Only the fifth
row of `PreprocessorLexer.cpp` has this overlap among the first five.
Shards list at most 50 non-equal rows. The totals include unlisted rows.

The following groups share names among the first five. Recurrence alone
does not identify the underlying cause.

- `MacroArgs.cpp`, `MacroInfo.cpp`, `PPCaching.cpp`, `PreprocessorLexer.cpp`,
  `TokenConcatenation.cpp` and `TokenLexer.cpp` share the tuple
  `std::get<1>` for the lexer pointer and deleter. The first five of
  `MacroArgs.cpp`, `MacroInfo.cpp` and `TokenConcatenation.cpp` match in order.
- `DependencyDirectivesScanner.cpp` and `IdentifierTable.cpp` share the
  `SmallVector<char, 64>` destructor and the tree function at `stl_tree.h:1931`.
- `HeaderSearch.cpp` and `InitHeaderSearch.cpp` share the unsigned-key
  `DenseMap` function at `DenseMap.h:796`.
- `ProfileList.cpp` and `SanitizerSpecialCaseList.cpp` have no such repeats
  with another reader in their first five.

## Controls

[Run A](../RESULT.md) and this run used the same Slip
`c4b8f2cab04e220914d575e48091bf6c8c53765e`, Kiln
`b00f5e0dafa784e8a35620e4c373fff995343a5c`, g++ 13.3.0, GNU++23,
full destination, four stays, four slots and 9 GiB. This run added
`--outcome-digest first --cross-check-compiled`. The plan, declaration
and overlay IDs matched Run A. The comparison uses judgment 2 of plan 1.
The unpublished summary omits the individual assembly answers. The pinned
comparator read the retained assembly and corresponding source and image
symbol maps, checking the source shard ID against each verify result.
The three string comparisons account for all 284 accepted changed texts.

857/861 proposed, 103/104 accepted, 1 refused, 0 unparsed. Exit 1,
nothing published. The same 239 gap IDs plus one `digest_unknown` item
gave 240 proof gaps, all roots, and 0 conflicts. Only `SourceManagerTest.cpp`
differed in compiled code. It was one of the 44 collisions.
Wall 940.17 s, CPU 3633.37 s including children, sampled pool peak 10.52 GiB.
