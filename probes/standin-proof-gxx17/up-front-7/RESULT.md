digest: 88 equal / 4 equal in core / 0 different / 12 unknown of 104; compiled: 103 equal, 1 different; false equal: 0; proposed 857 of 861; accepted 103 of 104; conflicts 0, gaps 239

# Digest rerun on the stand-in reduced from real code

Slip `7c169cfd0fb142df79ad6d2fafaf25bd55cd99c4` (UNLANDED, unreviewed digest) with
Kiln `7a1263f1705fd2a64f1a5ff954fbde355e3d9e67`. Clang Basic into full LLVM,
GNU++23, level 22, closed world, `-DNDEBUG`, g++ 13.3.0 and libstdc++ 13
(Debian 13.3.0-16), aarch64, `SLIP_TRIAL_REACH_HOLDS=1` in
`up-front-5`, `up-front-6` and `up-front-7`. Two workers, 9 GiB scheduling budget.
The [previous pass](../up-front-6/RESULT.md) used Kiln `6dc12d83b13d`.
This pass used the same 104 commands, 318 owned files and four declared
stays, a fresh store and `--outcome-digest first --cross-check-compiled`
in plain mode. All input hashes matched before and after.

Even without `--back-out`, the first judged plan reads the switch at
`crates/slip_cli/src/migrate_run.rs:821` and asks `reach_group` to keep
functions found only through declarations that stay, repeating the fold
if any join. All three reports have `reach_folds = 1` with empty unit and
file lists, so disabling the switch would skip this check and its trace
while leaving the four stays and 857 proposed movers unchanged.

## Changes by reader

[Reader table](readers.tsv) joins the two judged images by unique main filename.
Twenty readers moved from unknown to equal, bringing the total from 68 to 88.
One reader moved from unknown to equal in core. All previous equal and
equal-in-core results held. Each cell counts readers.

| Previous → current | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| equal | 68 | 0 | 0 | 0 |
| equal in core | 0 | 3 | 0 | 0 |
| different | 0 | 0 | 0 | 0 |
| unknown | 20 | 1 | 0 | 12 |

- equal in core → equal in core (3) — `CharInfoTest.cpp`, `DarwinSDKInfoTest.cpp`, `DiagnosticTest.cpp`.
- unknown → equal in core (1) — `SourceManagerTest.cpp`.
- unknown → unknown (12) — `AArch64.cpp`, `ARM.cpp`, `DarwinSDKInfo.cpp`, `FileManager.cpp`, `OSTargets.cpp`, `ObjCRuntime.cpp`, `PPC.cpp`, `PPMacroExpansion.cpp`, `SarifTest.cpp`, `SourceManager.cpp`, `TargetID.cpp`, `Targets.cpp`.

Among the 17 readers with a previous unknown on `SLocEntry::SLocEntry()`,
15 are now equal, one is equal in core and one is unknown. None still
lists that constructor key as unequal.

## Construction of the move

Ordinary stays whose first placement
owner is outside namespace scope follow that owner. The root namespace is selected as a whole.
An entry seen by two readers counts twice.

No entries were dropped for any owner kind.

| Construction refusal | Readers |
|---|---:|
| `Clash` | 0 |
| `DestinationAmbiguous` | 1 |
| `DifferentTargets` | 0 |
| `Redundant` | 0 |

## Unknowns

Counts include live rows in readers with a different overall verdict.
A reader can have rows with more than one reason. A refused move has no row key or location.

| Reason | Rows | Readers | New | Example |
|---|---:|---:|---|---|
| NotCovered(type as written) | 12 | 10 | no | `PPMacroExpansion.cpp`, `aa678368b92d72c59b5ca7eabc500954`, function `llvm::format_object<int, int, int>::snprint(char *, unsigned int) const` at `src/llvm/include/llvm/Support/Format.h:110:7` |
| RefersToUnkeyable(Unsupported) | 1 | 1 | no | `FileManager.cpp`, `9085c1946a5dde364ce4a7c61de79a15`, function `llvm::hashing::detail::hash_combine_recursive_helper::combine_data<unsigned long>(unsigned long &, char *, char *, unsigned long)` at `src/llvm/include/llvm/ADT/Hashing.h:507:9` |
| DestinationAmbiguous: `clang::operator==` and `llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)` | 0 | 1 | no | `SourceManager.cpp`, unit only, no row key or place |

These groups count each unknown reader once.

- 10 with `NotCovered(type as written)`.
- 1 with `RefersToUnkeyable(Unsupported)`.
- 1 with `DestinationAmbiguous`.

### Declarations behind the unknown rows

With `SLIP_MEASURE_UNKEYABLE=1` each parse logs the declaration named
by `UnknownReason::decl()`, its AST kind and its location. The table
counts each live reader and row key once. When both sides are unknown,
the comparison takes the source reason first. [Declaration details](unkeyable.tsv)
include the side and the referring row for each occurrence.

Only one live occurrence remains.

| Declaration kind | Rows | Readers | Example declaration and referring row |
|---|---:|---:|---|
| `CXXRecord` | 1 | 1 | source `src/llvm/include/llvm/ADT/Hashing.h:252:8` from `FileManager.cpp`, `9085c1946a5dde364ce4a7c61de79a15` at `src/llvm/include/llvm/ADT/Hashing.h:507:9` |

**One live reference still lacks a key.** In `FileManager.cpp`,
`llvm::hashing::detail::hash_combine_recursive_helper::combine_data<unsigned long>`
at `src/llvm/include/llvm/ADT/Hashing.h:507:9` has row key
`9085c1946a5dde364ce4a7c61de79a15`. Both parses name a `CXXRecord`
at `Hashing.h:252:8`, the declaration of `struct hash_state`.
Kiln gives `RefersToUnkeyable` the second field
`UnkeyableReason::Unsupported`. The class is defined at namespace scope
inside `llvm::hashing::detail`. The enclosing helper
`hash_combine_recursive_helper` has a `hash_state state` data member
at line 489. Its `combine_data<unsigned long>` member function assigns
`state = state.create(buffer, seed)` on the first full buffer (line 521)
and calls `state.mix(buffer)` on later full buffers (line 525). The
two log entries describe one reader-row occurrence. The reason names
the declaration and does not select a particular expression.

The previous pass recorded 32 live references to declarations without keys.
The next table tracks the same reader and row key in the new pass.
A row absent from the unequal list is no longer reported as unequal.
The record does not distinguish an equal row from one that left the live set.

| Previous referring entity | Previous rows | Same reason | Other unequal | No longer listed |
|---|---:|---:|---:|---:|
| `SLocEntry constructor` | 17 | 0 | 0 | 17 |
| `SmallSetIterator constructors` | 14 | 0 | 0 | 14 |
| `hash_combine_recursive_helper::combine_data` | 1 | 1 | 0 | 0 |

[All 32 previous occurrences](previous-unkeyable.tsv) give the reader, key and current digest.

## Equal in core

These totals cover all listed live rows, including those in units with
another verdict. Initialization order is a unit property.

| Component | Rows | Readers | Example |
|---|---:|---:|---|
| `position` | 0 | 0 | — |
| `name_text` | 0 | 0 | — |
| `spelled_text` | 30 | 5 | — |
| `init_order` | — | 0 | — |

The four readers judged equal in core account for 29 rows, all
`spelled_text`.

| Reader | Position | Name text | Spelled text | Initialization order |
|---|---:|---:|---:|---:|
| `CharInfoTest.cpp` | 0 | 0 | 16 | 0 |
| `DarwinSDKInfoTest.cpp` | 0 | 0 | 7 | 0 |
| `DiagnosticTest.cpp` | 0 | 0 | 1 | 0 |
| `SourceManagerTest.cpp` | 0 | 0 | 5 | 0 |

The remaining row belongs to `SarifTest.cpp`, which has two unknown
rows. All live unequal rows fit within the listing limit of 50 per reader.

## Differences

No live row was different, added or removed. The [first-difference table](differences.tsv) therefore has no samples.

**The compiler disagreement is outside the five spelled-text rows.**
The previous unknown in `SourceManagerTest.cpp` no longer appears.
All five rows now marked equal in core are test bodies at lines 128,
175, 296, 344 and 456. The body with the register change does not
appear in that list. The reader's overall verdict is equal in core.
This verdict still requires the compiled comparison.

## Decisions and items

Of 104 readers, **88** were decided by records
including the digest and **15** needed the compiler
(4 with equal undecided rows and
11 with differing rows).
Of the 88, five were already accepted by the original records and 83 were
undecided before the digest. All 104 went through the compiler.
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
The compiler's first difference was in
`isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody`, where
`adrp x25, :got:_ZTVN4llvm19TrivialModuleLoaderE` became
`adrp x24, :got:_ZTVN4llvm19TrivialModuleLoaderE`.

## Cost

Wall time 1,750.26 s. Peak sampled pool use
10.86 GiB of 16 GiB, measured once per minute as
current usage less inactive file pages. Exit 1.
The two-judgment limit ended the first plan without publication.
No memory stop, panic or retry.

The table ranks the five slowest readers by their longest logged job
over all map and verify phases. The phase number is the stored round.
Verification includes digest work. The job logs do not separately time
the digest or include the external compiled comparison.

| Reader | Phase | Wall (s) | Peak RSS (MiB) |
|---|---|---:|---:|
| DiagnosticIDs.cpp | `verify.9223372036854775809` | 30.742 | 1051.5 |
| Targets.cpp | `verify.9223372036854775809` | 26.469 | 1448.0 |
| SourceManagerTest.cpp | `verify.9223372036854775809` | 22.575 | 1212.5 |
| PPDirectives.cpp | `verify.9223372036854775809` | 21.222 | 1130.0 |
| PPMacroExpansion.cpp | `verify.9223372036854775808` | 20.856 | 1193.9 |
