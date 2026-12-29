digest: 68 equal / 3 equal in core / 0 different / 33 unknown of 104; compiled: 103 equal, 1 different; false equal: 0; proposed 857 of 861; accepted 103 of 104; conflicts 0, gaps 239

# Digest rerun on the stand-in reduced from real code

Slip `72e8db7d2cd71453cc78056276c2bc66e4788d48` (UNLANDED, unreviewed digest) with
Kiln `6dc12d83b13d77e3b83823d5b7a8ee365a3beb71`. Clang Basic into full LLVM,
GNU++23, level 22, closed world, `-DNDEBUG`, g++ 13.3.0 and libstdc++ 13
(Debian 13.3.0-16), aarch64. Two workers, 9 GiB scheduling budget.
The [previous pass](../up-front-5/RESULT.md) used Kiln `b00f5e0dafa7`.
This pass used the same 104 commands, 318 owned files and four declared
stays, a fresh store and `--outcome-digest first --cross-check-compiled`
in plain mode. All input hashes matched before and after.

## Changes by reader

[Reader table](readers.tsv) joins the two judged images by unique main filename.
Each cell counts readers. Compared with 33 digest accepts previously, the new pass has 35 more. The names below cover every non-equal destination.

| Previous → current | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| equal | 33 | 0 | 0 | 0 |
| equal in core | 0 | 3 | 0 | 0 |
| different | 9 | 0 | 0 | 3 |
| unknown | 26 | 0 | 0 | 30 |

- equal in core → equal in core (3) — `CharInfoTest.cpp`, `DarwinSDKInfoTest.cpp`, `DiagnosticTest.cpp`.
- different → unknown (3) — `MacroInfo.cpp`, `PreprocessorLexer.cpp`, `TokenLexer.cpp`.
- unknown → unknown (30) — `AArch64.cpp`, `ARM.cpp`, `AVR.cpp`, `DarwinSDKInfo.cpp`, `Diagnostic.cpp`, `FileManager.cpp`, `Lexer.cpp`, `LoongArch.cpp`, `M68k.cpp`, `ModuleMap.cpp`, `OSTargets.cpp`, `ObjCRuntime.cpp`, `PPC.cpp`, `PPDirectives.cpp`, `PPExpressions.cpp`, `PPLexerChange.cpp`, `PPMacroExpansion.cpp`, `PreprocessingRecord.cpp`, `Preprocessor.cpp`, `RISCV.cpp`, `Sarif.cpp`, `SarifTest.cpp`, `ScratchBuffer.cpp`, `SourceLocation.cpp`, `SourceManager.cpp`, `SourceManagerTest.cpp`, `SourceMgrAdapter.cpp`, `TargetID.cpp`, `Targets.cpp`, `X86.cpp`.

For the 44 readers previously flagged for redundant imports, the new verdicts are 26 equal, 18 unknown.

For the 12 readers previously flagged for different digests, the new verdicts are 9 equal, 3 unknown.

## Construction of the move

Ordinary stays whose first placement
owner is outside namespace scope follow that owner. The root namespace is selected as a whole.
The count is per reader,
so an entry seen by two readers counts twice.

The filter dropped 0 entries in 0 readers. No owner kind had a nonzero count.

| Construction refusal | Readers |
|---|---:|
| `Clash` | 0 |
| `DestinationAmbiguous` | 1 |
| `DifferentTargets` | 0 |
| `Redundant` | 0 |

## Unknowns

Counts include live rows in readers with a different overall verdict.
A unit refusal has no row or source location. A reader can have several
reasons. The previous pass had both live-row reasons and the same map refusal
kind. The new pin supplies both entities in the ambiguity diagnostic.

The 33 unknown readers split into 22 with only `RefersToUnkeyable(Unsupported)`,
seven with only `NotCovered(type as written)`, three with both and one
whose move could not be constructed. The `SLocEntry` constructor below
accounts for 17 of the 32 unsupported-reference rows.

| Reason | Rows | Readers | New | Example |
|---|---:|---:|---|---|
| RefersToUnkeyable(Unsupported) | 32 | 25 | no | `Diagnostic.cpp`, `49397b78b9b5b03e8528d24f48b97e1b`, function `clang::SrcMgr::SLocEntry::SLocEntry()` at `src/clang/include/clang/Basic/SourceManager.h:492:3` |
| NotCovered(type as written) | 12 | 10 | no | `PPMacroExpansion.cpp`, `aa678368b92d72c59b5ca7eabc500954`, function `llvm::format_object<int, int, int>::snprint(char *, unsigned int) const` at `src/llvm/include/llvm/Support/Format.h:110:7` |
| DestinationAmbiguous: `clang::operator==` and `llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)` | 0 | 1 | no | `SourceManager.cpp`, unit only, no row key or place |

## Equal in core

These totals cover all listed live rows, including those in units with
another verdict. Initialization order is a unit property.

| Component | Rows | Readers | Example |
|---|---:|---:|---|
| `position` | 0 | 0 | — |
| `name_text` | 0 | 0 | — |
| `spelled_text` | 30 | 5 | — |
| `init_order` | — | 0 | — |

The store lists 30 of 30 live equal-in-core rows. The three readers judged equal in core account for 24. The remaining six occur in unknown readers, five in `SourceManagerTest.cpp` and one in `SarifTest.cpp`. The 50-row listing cap omitted no live differences or unknowns.

## Byte comparison

No reader had a different digest with equal compiled code. There are no
new first-difference nodes to group by kind, parent or file.
The [cast sample](casts.tsv) uses the 61 keys from the [previous
explanation](../up-front-5/EXPLAIN.md). The replay compares the source
stream under the move with the image stream under identity. The [new differences table](differences.tsv)
has only its header because the set to sample is empty.

All 61 original keys were available. All 61 streams matched byte for byte.
Zero rows still differ at the cast node, including the three sampled in
readers whose overall verdict is unknown.

The judged image has no live different, added or removed rows.

The three previously different readers that now return unknown are
`MacroInfo.cpp`, `PreprocessorLexer.cpp` and `TokenLexer.cpp`. Each has
one unknown live row, the same key `49397b78b9b5b03e8528d24f48b97e1b`,
`clang::SrcMgr::SLocEntry::SLocEntry()` at
`src/clang/include/clang/Basic/SourceManager.h:492`.
The reason is `RefersToUnkeyable(Unsupported)`. The constructor initializes
`File`, a member of an anonymous union. The stored reason does not identify
the unsupported reference. The same key is unknown in `SourceManagerTest.cpp`.

At this pin the cast path is a list of `Role::BaseSpec`
(`kiln_ast/src/roles.rs:323`). Each step writes the base's type
(`kiln_sema/src/outcome/stream.rs:445–449`). This replaces the raw
base-specifier indices observed in the previous byte comparison.

## Decisions and items

Of 104 readers, **68** were decided by records
including the digest and **35** needed the compiler
(4 with equal undecided rows and
31 with differing rows).
All 68 digest accepts were also equal under the compiler.
Five were already accepted by the original records. Of the 99 undecided by
those records, 63 became digest accepts. The cross-check compiled all 104.
[Items](items.tsv) lists 0 conflicts and 239 gaps.
Refused readers (1) — `SourceManagerTest.cpp`.

`SourceManagerTest.cpp` — 3 Added, 229 Changed, 1 DerivedChanged, 3 DerivedIndeterminate, 3 Removed.

All 239 items are open `proof` findings labelled `gap` for
`SourceManagerTest.cpp`. The report takes findings from refused readers
and groups them by cause ID (`sweep/control/conflicts.rs`, functions
`rows` and `group`). Here one reader has 239 distinct causes at 236
source locations. Each cause has one reader. No item comes from a reader
released by the compiler. For example, item `68e81d0b9bede138` at
`SourceManagerTest.cpp:27:1` says `Removed: <using_directive clang>`.
These are verification findings, separate from the digest's one unknown
constructor row. The compiler's first difference was in
`isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody`, where
`adrp x25, :got:_ZTVN4llvm19TrivialModuleLoaderE` became
`adrp x24, :got:_ZTVN4llvm19TrivialModuleLoaderE`.

## Cost

Wall time 1,745.21 s. Peak sampled pool use
10.64 GiB of 16 GiB, measured once per minute as
current usage less inactive file pages. Exit 1.
The two-judgment limit ended the first plan without publication.
No memory stop, panic or retry.

The next table ranks readers by their longest logged job
over all map and verify phases. The phase number is the stored round.
Verification includes digest work. The job logs do not separately time
the digest or include the external compiled comparison.

| Reader | Phase | Wall (s) | Peak RSS (MiB) |
|---|---|---:|---:|
| DiagnosticIDs.cpp | `verify.9223372036854775809` | 30.551 | 1093.5 |
| Targets.cpp | `verify.9223372036854775809` | 26.800 | 1468.4 |
| SourceManagerTest.cpp | `verify.9223372036854775809` | 22.609 | 1195.1 |
| PPDirectives.cpp | `verify.9223372036854775809` | 21.643 | 1142.9 |
| PPMacroExpansion.cpp | `verify.9223372036854775809` | 20.384 | 1122.5 |
