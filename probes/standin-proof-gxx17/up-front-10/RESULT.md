front end head with the emission-order family OPEN: no equal of this run is a proof; variable / enumeration visibility rows and one out-of-class definition case can read equal wrongly. All figures below describe this unreviewed measurement only.

digest: 93 equal / 5 equal in core / 2 different / 4 unknown of 104; compiled: 103 equal, 1 different; false equal: 0; proposed 857 of 861; accepted 103 of 104

`decided_by_digest` 93, exit 1, wall 1742.41 s, sampled pool peak 8.85 GiB.
Slip `93e0c2ba9e395fcba411c52253bc02756ecfafe2`, Kiln `f07b98767750dc0d017275568c63bf9f786e646e` (UNLANDED, unreviewed).

# Digest run 5 on the stand-in reduced from real code

Slip `93e0c2ba9e395fcba411c52253bc02756ecfafe2`, Kiln `f07b98767750dc0d017275568c63bf9f786e646e`.
UNLANDED, unreviewed. The run 5 commit changed only the front-end pin.
Clang Basic into full LLVM, GNU++23, level 22, closed world, `-DNDEBUG`,
g++ 13.3.0 and libstdc++ 13 (Debian 13.3.0-16), aarch64.
Two workers, 9 GiB scheduling budget, 16 GiB shared pool.
`SLIP_MEASURE_UNKEYABLE=1`, `SLIP_TRIAL_REACH_HOLDS` unset.

## Run conditions

[Run 3](../up-front-7/RESULT.md) used Slip
`7c169cfd0fb142df79ad6d2fafaf25bd55cd99c4` with Kiln
`7a1263f1705fd2a64f1a5ff954fbde355e3d9e67`.
Both used the same 104 commands, 318 owned files and four declared
stays, a fresh store and `--outcome-digest first --cross-check-compiled`
in plain mode. All input hashes and timestamps matched before and after.

I ran the [three unchanged-source controls](../up-front-9/RESULT.md)
before the migration, with GNU++23, GCC 13 headers and `-DNDEBUG`.
The explicit function instantiation in `mini.cpp` still gave
`NotCovered(place where a function is emitted)`. The member call in
`member.cpp` and the standard library call in `string.cpp` both gave
Equal. The [partial fourth pass](../up-front-9/RESULT.md) had stopped
after 34 of 35 readers gave the emission-place reason. The transition
table uses the last complete run, run 3.

Each visibility count below is the number of commands containing that
exact option. The visibility limitations in the opening warning apply.

| Option | Commands of 104 |
|---|---:|
| `-fvisibility=hidden` | 0 |
| `-fvisibility=protected` | 0 |
| `-fvisibility-inlines-hidden` | 104 |
| `-fvisibility-ms-compat` | 0 |

Run 3 set `SLIP_TRIAL_REACH_HOLDS=1` and recorded one reach fold with
empty unit and file lists. Run 5 left it unset and recorded no such
entry. Both plans kept the same four names and proposed the other 857
of 861. Although the overlay IDs differ, all 265 file records match
between runs, including source and image hashes and edit spans.

## Changes by reader

[Reader table](readers.tsv) joins the two judged images by unique main
filename. Each cell counts readers. The list names every reader outside
the equal → equal cell.

| Previous → current | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| equal | 84 | 0 | 2 | 2 |
| equal in core | 0 | 4 | 0 | 0 |
| different | 0 | 0 | 0 | 0 |
| unknown | 9 | 1 | 0 | 2 |

- equal → different (2) — `DependencyDirectivesScanner.cpp`, `IdentifierTable.cpp`.
- equal → unknown (2) — `ParsedAttrInfo.cpp`, `Preprocessor.cpp`.
- equal in core → equal in core (4) — `CharInfoTest.cpp`, `DarwinSDKInfoTest.cpp`, `DiagnosticTest.cpp`, `SourceManagerTest.cpp`.
- unknown → equal (9) — `AArch64.cpp`, `ARM.cpp`, `DarwinSDKInfo.cpp`, `OSTargets.cpp`, `ObjCRuntime.cpp`, `PPC.cpp`, `PPMacroExpansion.cpp`, `TargetID.cpp`, `Targets.cpp`.
- unknown → equal in core (1) — `SarifTest.cpp`.
- unknown → unknown (2) — `FileManager.cpp`, `SourceManager.cpp`.

### Recovery of run 3

84 of the 88 previously equal readers are equal in this pass.
Those no longer equal are `DependencyDirectivesScanner.cpp`, `IdentifierTable.cpp`, `ParsedAttrInfo.cpp`, `Preprocessor.cpp`.

### Readers with another verdict

| Reader | Verdict | Reason or component | Compiled |
|---|---|---|---|
| `CharInfoTest.cpp` | equal in core | spelled_text (16) | equal |
| `DarwinSDKInfoTest.cpp` | equal in core | spelled_text (7) | equal |
| `DependencyDirectivesScanner.cpp` | different | the items of the unit that no row has are not equal | equal |
| `DiagnosticTest.cpp` | equal in core | spelled_text (1) | equal |
| `FileManager.cpp` | unknown | RefersToUnkeyable(Unsupported) (1) | equal |
| `IdentifierTable.cpp` | different | the items of the unit that no row has are not equal | equal |
| `ParsedAttrInfo.cpp` | unknown | NotCovered(place where a function is emitted) | equal |
| `Preprocessor.cpp` | unknown | NotCovered(place where a function is emitted) | equal |
| `SarifTest.cpp` | equal in core | spelled_text (1) | equal |
| `SourceManager.cpp` | unknown | source: the front end refuses the move of the plan: DestinationAmbiguous: `clang::operator==` and `llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)` | equal |
| `SourceManagerTest.cpp` | equal in core | spelled_text (5) | different |

## Definition order in the written image

This is a source-order check on the applied edits. I used each overlay
span's byte ranges in both files, checked that successive ranges were
in order and disjoint on both sides, and compared every intervening
byte and both tails. Across the image, 15,414 replacements changed
names or their qualification, including the spelling of `operator<<`.
The only other edits were 6 inserted closing and opening pairs.
No hunk added a using-declaration, alias, forward declaration or other
declaration beyond those namespace openings. None moved text or deleted
a declaration. In this sense all 104 readers retain the written order
of the definitions. The edits do not establish the order in which the
compiler emits code.

| Files in the overlay | Count |
|---|---:|
| Name tokens only | 259 |
| Namespace split, with or without name edits | 1 |
| No edit | 5 |
| Any other hunk | 0 |

[File audit](file-order.tsv) covers every overlay path. The
[reader audit](reader-order.tsv) intersects each judged verification
shard's input paths, including its main file, with these paths. A reader
counts once even when it sees several splits. [All inserted pairs](splits.tsv)
give the source positions. The first three follow.

| File | Source line and column | Inserted pair |
|---|---|---|
| `src/clang/include/clang/Basic/CharInfo.h` | 41:1 | `} namespace clang {` |
| `src/clang/include/clang/Basic/CharInfo.h` | 43:2 | `} namespace llvm {` |
| `src/clang/include/clang/Basic/CharInfo.h` | 114:1 | `} namespace clang {` |

## Equal readers exposed to namespace splits

17 readers see a split file. Of these, 13
read equal in the digest. A namespace split can change generated code
even with the same written definition order. The equal readers exposed
to that risk are `CharInfo.cpp`, `Diagnostic.cpp`, `HeaderMap.cpp`, `Lexer.cpp`, `LiteralSupport.cpp`, `Module.cpp`, `ModuleMap.cpp`, `PPDirectives.cpp`, `PPExpressions.cpp`, `PPMacroExpansion.cpp`, `Pragma.cpp`, `TargetInfo.cpp`, `TokenConcatenation.cpp`.

The other readers of a split file are `CharInfoTest.cpp`, `DependencyDirectivesScanner.cpp`, `IdentifierTable.cpp`, `Preprocessor.cpp`.

### Checks on the split header and generated code

The [full-context diff](CharInfo.h.diff) shows three runs that stay
in place. Each has two inserted close/reopen pairs. They surround
`isASCII(char)` at lines 41–43, `isDigit` at 114–117 and `isHexDigit`
at 144–147. The latter two now use `using namespace ::llvm::charinfo`.
The order of the definitions is unchanged.

The GNU cross-check returned equal for both `IdentifierTable.cpp` and
`DependencyDirectivesScanner.cpp`. They have 1,277 and 1,029 equal live
rows respectively. For each, the digest difference is confined to the
items of the unit outside these rows. A text search of their 430 and
392 recorded input paths (439 distinct files), including changed image
text, found no file-scope assembly statement, `#pragma weak`,
`#pragma redefine_extname`, `#pragma comment(lib)` or alias attribute.
System headers contain assembly labels for individual declarations.

For `IdentifierTable.cpp` I used the Kiln driver at the pin above on
both trees at the same temporary path. I kept the database options
except for replacing `-c -O3` and the object output with
`-S -emit-llvm -O0` and an IR output, and dropping the rejected GCC
flag `-fno-lifetime-dse`. No `-g` was used. I matched unchanged symbols
first, mapped the namespace from `clang` to `llvm`, and used LLVM 19
demangling for the 128 remaining pairs with changed substitutions.
The matching is one-to-one.

- Defined function sets matched, 641 on each side.
- Resolving the numbered attribute groups to their contents gave zero
  differences, including zero `nounwind` changes.
- The 641 `define` lines had identical function order under the mapping.

These checks cover definition names, function attribute groups and order.
They do not compare every instruction in the IR.

### Reduced from real code

The [source](source.cpp) and [image](image.cpp) need no include, stay,
attribute, using-directive or split. The only text change is the
replacement of two occurrences of `clang` by `llvm`. The [driver](compare.rs)
writes both sides in turn to the same scratch file `unit.cpp`. It passes
the whole source namespace to `DeclIdentityMove::with_stays`, with no
stays in this pair, and uses identity on the image. The result was

```text
Different unit_equal=false init=Equal live=7 non_equal=0
```

In an empty scratch directory with the three files, use the release
dependencies from this build of Slip at the pins above. Set `dep` to its
`target/release/deps` directory, containing one build of each crate.

```sh
rustc -C lto=thin -C opt-level=1 --edition=2024 -L "dependency=$dep" \
  --extern kiln_driver="$(echo "$dep"/libkiln_driver-*.rlib)" \
  --extern kiln_ast="$(echo "$dep"/libkiln_ast-*.rlib)" compare.rs -o compare
./compare source.cpp image.cpp -std=gnu++23
```

The call `f(0)` still selects `f(int)`. The image adds a rejected
candidate `f(B)`. Kiln creates the declaration of the implicit copy
constructor of `B` earlier. The copy of `A` uses that of `B`, so both
belong to the same group of functions emitted on use. In
`kiln_sema/src/outcome/order.rs` lines 119–133 and 166–190, their
order in that group depends on the definition indices. In the source
they are A before B (91, 93), in the image B before A (84, 95).
Deleting the declaration of `f(B)`, deleting the call in `g`, or
replacing the last namespace body with `B h(B& b){ return b; }` each
gave Equal when applied separately on both sides.

I compared the live function definitions of each full reader using
the mapped keys, emission kinds, references to other live functions
and relative definition order. Only one function changes relative
position in each reader. Both are implicit special members of
`ObjCRuntime`.

| Reader | Matched function keys | Constructor | Key | Source → image definition index |
|---|---:|---|---|---|
| `IdentifierTable.cpp` | 857 | copy | `6db7e8a313f89ba375e657d13cfe39ea` | 115425 → 109817 |
| `DependencyDirectivesScanner.cpp` | 609 | move | `bbdb3743107ffc4dc3b9b2e13157e48c` | 107334 → 101726 |

In isolated copies, removing only the declaration
`raw_ostream &operator<<(raw_ostream &out, const ObjCRuntime &value);`
at `clang/Basic/ObjCRuntime.h:509` on each side changed **both**
comparisons to Equal. All 1,277 and 1,029 live rows still matched.
The real `CharInfo.h` with a caller of `isLowercase` and `isDigit` alone
gave Equal. In the full `IdentifierTable.cpp` pair, removing the three
stayers' `LLVM_READNONE` and `LLVM_READONLY` attributes still gave
Different. Replacing the two stayers' local using-directives with
qualified table and flag references also left Different. The controls
point to implicit constructor order in the model. The namespace split
was unnecessary for the reduced alarm.


## Construction of the move

Ordinary stays whose first placement
owner is outside namespace scope follow that owner. The root namespace is selected as a whole.
The count is per reader,
so an entry seen by two readers counts twice.

The filter dropped no entries in any reader.

| Construction refusal | Readers |
|---|---:|
| `Clash` | 0 |
| `DestinationAmbiguous` | 1 |
| `DifferentTargets` | 0 |
| `Redundant` | 0 |

### Image parsing and source move checks

All 104 verification shards for the judged image have status `ok`
and zero errors. **0 images failed to parse**, including 0 of the
103 readers with an accepted source move. The one refused move was
`DestinationAmbiguous` in `SourceManager.cpp`. Its image parsed too.
A failed image can prevent the source check, so the two counts should
be taken separately.

For a historical comparison without declared stays, the [first plan of
stand-in run 6](../run-6/judgments.json) used Slip
`cc7ecfb5d957105e3fba19b7b6e044f33cf76b06` and proposed all 861 moves.
Its initial image failed to parse in 92 of 104 readers. The same
plan after local spelling trials had 43 parse failures, 41 reporting
`TargetOptions` and two reporting `isASCII` redefinitions.
That older run predates the outcome digest comparison. Its retained
summary has no corresponding source move refusal counts or per-reader
move acceptance for the parse failures. Both are **not available**.
A proposal alone does not establish acceptance by the front end.


## Unknowns

Counts include live rows in readers with a different overall verdict.
A reader can have rows with more than one reason. Unit-wide reasons have no row key or location.

| Reason | Rows | Readers | New | Example |
|---|---:|---:|---|---|
| RefersToUnkeyable(Unsupported) | 1 | 1 | no | `FileManager.cpp`, `9085c1946a5dde364ce4a7c61de79a15`, function `llvm::hashing::detail::hash_combine_recursive_helper::combine_data<unsigned long>(unsigned long &, char *, char *, unsigned long)` at `src/llvm/include/llvm/ADT/Hashing.h:507:9` |
| DestinationAmbiguous: `clang::operator==` and `llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)` | 0 | 1 | no | `SourceManager.cpp`, unit only, no row key or place |
| NotCovered(place where a function is emitted) | 0 | 2 | yes | `ParsedAttrInfo.cpp`, unit only, no row key or place |

For `Preprocessor.cpp` the callee kind is **not available**. Kiln
`outcome/order.rs:112` supplies a unit-wide fact without a callee.
The stored reason has no declaration, row key or source position.

These groups count each unknown reader once.

- 2 with `NotCovered(place where a function is emitted)`.
- 1 with `RefersToUnkeyable(Unsupported)`.
- 1 with `DestinationAmbiguous`.

### Declarations behind the unknown rows

With `SLIP_MEASURE_UNKEYABLE=1` each parse logs the declaration named
by `UnknownReason::decl()`, its AST kind and its location. The table
counts each live reader and row key once. When both sides are unknown,
the comparison takes the source reason first. [Declaration details](unkeyable.tsv)
include the side and the referring row for each occurrence.

The one affected reader was `FileManager.cpp`. Its row refers to the class `hash_state` in `llvm::hashing::detail`.

| Declaration kind | Rows | Readers | Example declaration and referring row |
|---|---:|---:|---|
| `CXXRecord` | 1 | 1 | source `src/llvm/include/llvm/ADT/Hashing.h:252:8` from `FileManager.cpp`, `9085c1946a5dde364ce4a7c61de79a15` at `src/llvm/include/llvm/ADT/Hashing.h:507:9` |

**UndecidedQualifier** affected 0 listed live rows in 0 readers.

### Qualified names and unnamed namespaces

Kiln's `Display for UnknownReason` omits the namespace and name from
`UndecidedQualifier` (kiln_sema/src/outcome/mod.rs:289–327). The
stored reason therefore cannot give a full written chain. The place of
the referring declaration is available, and for `RefersToUnkeyable`
the measurement log also gives the referenced declaration's kind and
location. An unnamed namespace can be absent from the spelling even
when lookup passes through it.

| Lookup through an unnamed namespace | Rows | Readers |
|---|---:|---:|
| Yes | 0 | 0 |
| No | 0 | 0 |
| Undetermined | 0 | 0 |

### Previous type-as-written rows

The [12 previous occurrences](previous-type.tsv) of `NotCovered(type as written)` span
10 readers. Matching by reader and row key gives 0 with the
same reason, 0 with no row comparison because the
unit is unknown, 12 absent from a completed comparison and
0 listed with another result.
A missing comparison cannot establish that a row was resolved.
This pass lists 0 occurrences of this reason in
0 readers in total.

## Equal in core

These totals cover all listed live rows, including those in units with
another verdict. Initialization order is a unit property.

| Component | Rows | Readers | Example |
|---|---:|---:|---|
| `position` | 0 | 0 | — |
| `name_text` | 0 | 0 | — |
| `spelled_text` | 30 | 5 | — |
| `init_order` | — | 0 | — |

| Reader | Overall | Position | Name text | Spelled text | Initialization order |
|---|---|---:|---:|---:|---:|
| `CharInfoTest.cpp` | equal in core | 0 | 0 | 16 | 0 |
| `DarwinSDKInfoTest.cpp` | equal in core | 0 | 0 | 7 | 0 |
| `DiagnosticTest.cpp` | equal in core | 0 | 0 | 1 | 0 |
| `SarifTest.cpp` | equal in core | 0 | 0 | 1 | 0 |
| `SourceManagerTest.cpp` | equal in core | 0 | 0 | 5 | 0 |

### Compiled disagreement

As in run 3, `SourceManagerTest.cpp` was equal in core and failed the
compiled comparison. Its five `spelled_text` rows are other test bodies.
The first differing instruction in
`isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody`
was `adrp x25, :got:_ZTVN4llvm19TrivialModuleLoaderE` on the source side
and used `x24` on the image side. The reader was refused. The false-equal
count covers full digest equality only.

## Decisions and items

Of 104 readers, **93** were decided by records
including the digest and **10** needed the compiler
(2 with equal undecided rows and
8 with differing rows).
The digest accounted for all 93 record decisions. The cross-check compiled all 104 readers.
[Items](items.tsv) lists 0 conflicts and 239 gaps.
Refused readers (1) — `SourceManagerTest.cpp`.

`SourceManagerTest.cpp` — 3 Added, 229 Changed, 1 DerivedChanged, 3 DerivedIndeterminate, 3 Removed.

## Cost

Wall time 1,742.41 s. Peak sampled pool use
8.85 GiB of 16 GiB, measured once per minute as
current usage less inactive file pages. Exit 1.
The two-judgment limit ended the first plan without publication.
No memory stop, panic or retry.

The table ranks the five slowest readers by their longest logged job
over all map and verify phases. The phase number is the stored round.
Verification includes digest work. The job logs do not separately time
the digest or include the external compiled comparison.

| Reader | Phase | Wall (s) | Peak RSS (MiB) |
|---|---|---:|---:|
| DiagnosticIDs.cpp | `verify.9223372036854775809` | 30.653 | 1042.5 |
| Targets.cpp | `verify.9223372036854775809` | 27.352 | 1462.5 |
| SourceManagerTest.cpp | `verify.9223372036854775809` | 23.227 | 1212.6 |
| PPDirectives.cpp | `verify.9223372036854775809` | 20.978 | 1127.4 |
| PPMacroExpansion.cpp | `verify.9223372036854775809` | 20.670 | 1125.1 |
