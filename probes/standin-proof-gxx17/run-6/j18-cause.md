# Why these three readers held plan 8

RUN 6 TOOL (`proof/run6` `cc7ecfb5d957`, UNLANDED, SEVEN REVIEWED UNITS, MERGE UNREVIEWED), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`.

**The selected printer branch is the same on both sides for both
types.** Two tests failed a check on a dependency edge of a successful
substitution. The third failed the assembly comparison on a register
swap. [The pin accounting](J18.md) explains how this cost 406 moves.

## A. The three rows counted by WP-908

The two tests have six of the nine `DerivedIndeterminate` findings in
[the complete list](j18-findings.tsv). These are unevaluated
`decltype` substitution tests in GoogleTest. None is a directive.
Each row below pairs a successful match at gtest-printers.h:325:8
with a failed attempt at internal/custom/raw-ostream.h:66:8. The key
prefixes identify the full names, locations and digests in that list.

| Reader | Argument in source → image | FindFirstPrinter key | StreamSwitch key |
|---|---|---|---|
| FileEntryTest.cpp | clang::FileEntryRef → llvm::FileEntryRef | 507bc420 | 8c7d2712 |
| FileManagerTest.cpp | clang::FileEntryRef → llvm::FileEntryRef | 507bc420 | 8c7d2712 |
| FileManagerTest.cpp | clang::DirectoryEntryRef → llvm::DirectoryEntryRef | 180b5e32 | fcb71039 |

[The six J18 field replays](j18-substitutions.tsv) reproduce the stored
digests. All three pairs give these results.

* `FindFirstPrinter` is Substituted on both sides. In each case the
  source and image resolve to the same
  `testing::internal::internal_stream_operator_without_lexical_name_lookup::StreamPrinter::PrintValue<T, void>(const T &, std::basic_ostream<char> *)`
  in gtest-printers.h:233, with T as above. The reference key is unchanged
  (63f7d1d8 for FileEntryRef, 0fa1103c for DirectoryEntryRef). Every field
  before the edges is byte-equal. The edge count grows from 3 to 4 at byte
  1174. The image adds an edge to the existing forwarding template
  `llvm::operator<<(OStream &&, const T &)` at llvm/Support/raw_ostream.h:426,
  key 3bb7d0b61e. This is a dependency, not a selected new call.
  Neither declaration is a plan 8 mover. The difference is in a successful
  substitution, so `dropped_only` is false.
* The `StreamSwitch` partial specialization is Failed on both sides.
  Neither side selected an `operator<<` in this expression. Both keep the
  primary branch in internal/custom/raw-ostream.h:28, whose `printable`
  returns the input by reference. The attempt has a changed candidate
  record, and its edge to 3bb7d0b61e is present on both sides.
  `dropped_only` is true. These three rows do not increment the counter.

The outcome tags are 1 and 3 respectively in `slip_digest/src/subst.rs`.
`slip_verify/src/compare.rs` tests unmatched occurrences for failed
attempts in `dropped_only`. The three successful rows account for
`verify.relaxed.found_differs` of 1 and 2 exactly. The counter alone
does not identify them. The control's `Index::finding` in
`migrate_run/blame.rs` looks for a matching edit at the source or image
mark or a moving unit of the finding key. Neither is present. The
procedure does not charge the type argument for this edge.

## Why only three readers show ladder findings

The 477 findings have 279 distinct keys. Among the other 96 verify
rejections, 81 share at least one of these keys and their union covers
275. In the complete verify shards Preprocessor.cpp has 238,
HeaderSearch.cpp 214 and TokenLexer.cpp 213. This join uses all finding
keys including identical indeterminate rows. The four missing keys
are the two distinct pairs in the table above.

I matched the cached source and image assembly by input hashes and
used this revision's `compare_symbols` on them with the source and
image symbol records and owners. J17 and J18 give the same answer
for each reader. The row columns count the rows given to the compiler
decision, before the ladder lists findings.

| Reader | Changed | Removed | DerivedIndeterminate | Emitted with moved name | Comparison | found_differs |
|---|---:|---:|---:|---:|---|---:|
| FileEntryTest.cpp | 102 | 2 | 2 | 13 | Equal | 1 |
| FileManagerTest.cpp | 120 | 2 | 4 | 97 | Equal | 2 |
| SourceManagerTest.cpp | 232 | 2 | 3 | 95 | Differs | 0 |

In `migrate_run/second.rs`, `Covered::of` only calls WP-907's
`held_without_a_name` if no emitted entity has a moved name. That check
permits Changed and Removed and would bar DerivedIndeterminate. It
does not run for these readers. All rows have known places. For the two
equal answers `settle_undecided` then consults `found_in`, which refuses
both on the nonzero counters. For SourceManagerTest.cpp, the assembly
difference already refuses the reader. The ladder reports the reader's
findings, not just the row that prevented release.

## B. SourceManagerTest.cpp

At J15, J17 and J18, after the judge's symbol normalization,
`isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody` has
1,210 lines on each side. Exactly 49 differ. Every difference is
an exchange of x24 and x25 (44 x24 to x25 occurrences and 7 in the
other direction). The four register save and restore lines keep the
same register names. The first difference is
`adrp x25, :got:_ZTVN4llvm19TrivialModuleLoaderE` becoming the same
instruction with x24. There is no first non-register difference.
Stack offsets, calls and their order, symbols, constants and the
instruction sequence agree. The judge names no mover for the mismatch.
This describes the observed differences without claiming a general
register equivalence rule.

Four other test bodies differ only in printed string contents. The
counts of normalized lines containing changed text are 28 in
`getInvalidBOM`, 8 in `locationPrintTest`, 6 in
`isBeforeInTranslationUnit` and 2 in `getMacroArgExpandedLocation`.
The same five functions differ at all three judgments. No other
entity body differed.

The overlay inside the test (lines 575–667) adds `::llvm::` to
`FileEntryRef` (595), `TrivialModuleLoader` (599), `HeaderSearch`
and `HeaderSearchOptions` (600), `PreprocessorOptions` (602) and
`Token` (613). These are all its edits at each of the three judgments.
The cached pairs are at `-O3`. No `-O0` pair was available.

## What the apparent literal changes encode

[Field streams](j18-fields.tsv) give both records for four FileEntryTest.cpp
examples. [Candidate keys](j18-candidates.tsv) identify the added
operators and headers. The replay matches each stored digest. The
location names the node at the field boundary. The only change in each
stream is the count and members of an unresolved lookup set. Every old
candidate remains and every new key is a plan 8 mover. No literal
value changed.

| Row | First byte | Before → after | Added candidates |
|---|---:|---:|---|
| IntegerLiteral, MathExtras.h:537:26 | 606 | 5 → 19 | 10 equality and inequality operators from CustomizableOptional.h and 4 from FileEntry.h |
| CXXThisExpr, StringMap.h:273:60 | 654 | 2 → 12 | The same 10 from CustomizableOptional.h |
| static_assert, PointerIntPair.h:169:3 | 277 | 1 → 6 | 5 less-than operators from CustomizableOptional.h |
| DeclRefExpr, DenseMap.h:751:19 | 868 | 4 → 11 | 5 equality operators from CustomizableOptional.h and 2 from FileEntry.h |

The assertion appears as Removed and Added under keys 58fb894b and
1c626fd1 at one place. Comparing the source stream of the first with
the image stream of the second isolates the same kind of set expansion.
DenseMap.h is the DeclRefExpr example for this reader. Diagnostic.h:1359
belongs to a different reader and was not replayed.
