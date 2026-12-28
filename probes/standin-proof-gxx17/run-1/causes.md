# Why 723 entities stayed for inputs

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e53a61659e2d372b467e7b94ac0325496fdfdfbc, Kiln 67e0dfad13bc271bf6a61fa66d3ef76cde30a7f9
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge only: WITHOUT main (no front-end pin 4b3c3cae9c1e, no stays derived from the ledger, no #520) and WITHOUT the second round of WP-862. A command that no edit reaches can keep the old symbol.

**Judgment 10 took the proposal from 780 owned movers to 57.** The
engine had no narrower step left. All 85 refused readers had exhausted
their own files. The engine took the union of the moving declarations
in every file they read. Two diagnostics alone covered 665 of the 723
keys. Of the other 58, direct findings alone covered 56 and the GCC
string changes alone covered two. Judgment 12 kept another four in
`Cuda.cpp`, leaving the 53 in the [published image](REPORT.md).

## One step accounts for most of the loss

At judgment 10 the search had nothing left to propose. No named or
nearby unit supplied a fresh pin. The prior search took two judgments
and 30 remained, so the short-budget path did not trigger. The ordinary
`whole_files` path in `crates/slip_cli/src/migrate_run/sweep/control/stay.rs`
found no live mover in any of the 85 main files. It widened **all 85
together** to their inputs. A declaration need only occur in a file
the reader reads. It need not cause the error or even be used.

| Judgment 10 refusal class | Readers | Distinct entities held wide | Only this class |
|---|---:|---:|---:|
| Invalid operands comparing two `const SourceLocation` values | 41 | 524 | 161 |
| Undeclared `isOpenCLVersionContainedInMask` | 32 | 496 | 141 |
| Direct `Changed` finding | 10 | 297 | 56 |
| GCC changed string constant | 2 | 53 | 2 |
| **Union** | **85** | **723** | **360** |

The middle column overlaps. Of the 723 entities, 363 occur in multiple
classes. The 41 and 32 diagnostic groups share 355 keys. All four
classes share 51. For example, `Preprocessor.cpp` alone read files
covering 436 movers. The inputs included 56 keys in `OpenMPKinds.h` and
42 in `Diagnostic.h`.

* In the judgment 10 image of `clang/Basic/SourceLocation.h`, the
  type stayed in `clang`. The equality operator moved to `llvm` at
  line 189. The inequality operator stayed in `clang` at line 193,
  where line 194 still reads `return !(LHS == RHS);`.
* In `clang/Basic/OpenCLOptions.h` the helper at line 59 moved to
  `llvm`. The class at line 69 stayed in `clang`. Its unqualified
  call at line 123 could no longer find the helper.
* Of the ten finding readers, four had only `Changed` refutations,
  four also had additions and removals, and two also had
  `DerivedIndeterminate` refutations. For example, `LangOptions.cpp`
  had two direct differences in `llvm/Support/raw_ostream.h` at lines
  427 and 789.
* `CharInfoTest.cpp` covered 51 and `DarwinSDKInfoTest.cpp` covered
  27, with 25 in common. The two keys exclusive to the compiler
  class were `clang::DarwinSDKInfo` and `clang::parseDarwinSDKInfo`.
  These are exactly the two extra movers on main.

I decoded the retained survey's member facts, joined declaration paths
to each reader's recorded input paths and intersected with plan 5's
780 live owned keys. The 85 individual set sizes matched every recorded
`held` value. Their sum is 20,210 reader–entity incidences. The union
matches all 723 keys in the step, with no extras. No migration or
compilation was repeated.

## Trajectory against main

The [reference](https://github.com/christopherfretz/slip/blob/15f4ae08c8427cc42f09acc651fc77a413f97165/probes/standin-gxx17/REPORT.md)
used the same database on main `52449ac090a0`, Kiln `4b3c3cae9c1e`,
without the GCC judge. The following counts use all 861 owned keys.
Each plan subtracts only its owned `stay-explain` keys. The full stay
set also contains unowned keys.

* Accepted shows the total, then records alone (upper bound), equal
  undecided rows and comparison only. Held shows the total, then
  diagnostics, findings, compiler and other. An issue without a reader
  adds no reader.
* New stays after the judgment are named / reach / file / inputs /
  other owned consequences. A dash means none. Main shows its accepted
  total and its two refusal counts, diagnostics / findings.

| Plan | Judgment | Movers | Accepted | Held | New stays | Main movers | Main accepted (D/F) |
|---:|---:|---:|---|---|---|---:|---|
| 1 | 1 | 861 | 8 (1/7/0) | 96 (92/4/0/0) | — | 861 | 8 (92/4) |
| 1 | 2 | 861 | 19 (5/14/0) | 85 (43/40/2/0) | 4 / 0 / 0 / 0 / 0 | 861 | 21 (43/40) |
| 2 | 3 | 857 | 8 (1/7/0) | 96 (73/22/1/0) | — | 858 | 9 (73/22) |
| 2 | 4 | 857 | 19 (5/14/0) | 85 (3/80/2/0) | 2 / 6 / 0 / 0 / 29 | 858 | 21 (3/80) |
| 3 | 5 | 820 | 8 (1/7/0) | 96 (90/5/1/0) | — | 827 | 9 (87/8) |
| 3 | 6 | 820 | 19 (5/14/0) | 85 (73/10/2/0) | 0 / 0 / 33 / 0 / 6 | 827 | 21 (69/14) |
| 4 | 7 | 781 | 8 (1/7/0) | 96 (87/8/1/0) | — | 788 | 9 (84/11) |
| 4 | 8 | 781 | 19 (5/14/0) | 85 (73/10/2/0) | 1 / 0 / 0 / 0 / 0 | 788 | 21 (69/14) |
| 5 | 9 | 780 | 8 (1/7/0) | 96 (87/8/1/0) | — | 787 | 9 (84/11) |
| 5 | 10 | 780 | 19 (5/14/0) | 85 (73/10/2/0) | 0 / 0 / 0 / 723 / 0 | 787 | 21 (69/14) |
| 6 | 11 | 57 | 101 (3/98/0) | 3 (3/0/0/0) | — | 59 | 101 (3/0) |
| 6 | 12 | 57 | 103 (5/98/0) | 1 (1/0/0/0) | 0 / 0 / 4 / 0 / 0 | 59 | 103 (1/0) |
| 7 | 13 | 53 | 102 (3/99/0) | 2 (2/0/0/0) | — | 55 | 102 (2/0) |
| 7 | 14 | 53 | 104 (5/99/0) | 0 (0/0/0/0) | — | 55 | 104 (0/0) |

The [verify rows](judgments.json) precede compiler refusals. Each
plan's closing judgment has a retained rejected-reader list or a
publication verdict. The intermediate images do not save a separate
compiler tally. For judgments 3, 5, 7 and 9 I infer one compiler hold
from the identical `CharInfoTest.cpp` image and changed string as in
judgment 4, the positive verify shard and the GCC invocation history.
The Darwin reader failed to parse in those judgments. Both strings
were restored by judgment 11. No reader with a differing row needed
the compiler for acceptance.

**First difference.** Judgment 1 had the same reader outcomes and first
errors. Main logged one extra secondary “expected a type” in
`DiagnosticIDs.cpp`. Judgment 2 was the first difference in reader
outcome. Both had 21 positive verify shards. GCC refused two test
strings, leaving 19. The engine kept `StringSizerHelper` for a finding,
`TargetOptions` and `isASCII` for diagnostics, and
`isValidAsciiIdentifier` for emitted code. Main kept three, classing
`isASCII` as an ownership merge and leaving `isValidAsciiIdentifier`
moving. The proposals thus first differ at judgment 3.

Judgment 4 added two named units and six reach pins (five
`SourceLocation` comparisons and `scanSourceForDependencyDirectives`).
The fold added 29 dependent keys. Judgment 5 first changed the verify
refusal mix. Judgment 6 added 33 file pins, four more S7 keys and two
physical friends. Judgment 8 named `DarwinTargetInfo`. At judgment 10,
main's 728 input pins included the seven units already pinned earlier
here for reach or emitted code. Run 1 instead added the two Darwin
keys. The other 721 input pins were common. Both kept four more at
judgment 12.

## First errors in judgment 1

One first error per diagnosed reader gives just three normalized classes
and four literal messages. The caret lines are identical in these
examples. The namespace context or surrounding declarations changed.
Paths start at the LLVM project source root.

| Normalized message | Readers | File and line | Source | Image |
|---|---:|---|---|---|
| expected namespace name | 48 | `clang/lib/Basic/OpenMPKinds.cpp:20` | `using namespace clang;` | `using namespace clang;` |
| redefinition of ID | 43 (41 TargetOptions) | `clang/include/clang/Basic/TargetOptions.h:26` | `class TargetOptions {` | `class TargetOptions {` |
| same class, other spelling | (2 isASCII) | `llvm/include/llvm/ADT/StringExtras.h:124` | `inline bool isASCII(char C) { return static_cast<unsigned char>(C) <= 127; }` | `inline bool isASCII(char C) { return static_cast<unsigned char>(C) <= 127; }` |
| use of undeclared identifier ID | 1 | `clang/lib/Basic/CharInfo.cpp:11` | `using namespace clang::charinfo;` | `using namespace clang::charinfo;` |

## Why WP-799 released no differing rows

**No finding reader qualified.** All 197 reader occurrences across
82 distinct readers had at least one direct `changed` finding. Even
a single such row rules out the exception in `slip_verify::outcome::undecided`.
This leaves zero readers with only differing derived or undecided rows,
zero offered under that rule and zero awaiting a compiler or place
decision. The two string refusals were ordinary comparisons of readers
with equal undecided rows. Neither was a WP-799 candidate.

Counts below are per occurrence in all saved verify findings of the
held readers. Added and removed counts were equal in every judgment.
The unequal column counts `derived_indeterminate` with distinct pre/post
digests. Mixed readers have a derived change or unequal undecided digest
beside a direct difference. Judgments 11–14 have no finding holds.

| Judgment | Finding readers | Changed | Added and removed, each | Derived changed | Unequal undecided | Mixed readers | Derived or undecided only |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 4 | 227 | 4 | 0 | 2 | 1 | 0 |
| 2 | 40 | 5134 | 68 | 1 | 56 | 11 | 0 |
| 3 | 22 | 2611 | 51 | 1 | 126 | 13 | 0 |
| 4 | 80 | 7211 | 151 | 2 | 223 | 32 | 0 |
| 5 | 5 | 234 | 6 | 0 | 2 | 1 | 0 |
| 6 | 10 | 590 | 12 | 0 | 6 | 2 | 0 |
| 7 | 8 | 584 | 14 | 0 | 6 | 2 | 0 |
| 8 | 10 | 588 | 14 | 0 | 6 | 2 | 0 |
| 9 | 8 | 584 | 14 | 0 | 6 | 2 | 0 |
| 10 | 10 | 588 | 14 | 0 | 6 | 2 | 0 |

The shards contain 18,351 direct changes (289 distinct keys), 348 added
and 348 removed rows, four derived changes, 439 unequal and 271,027 equal
derived undecided occurrences. The ladder cited 301 of the 439 unequal
occurrences. Either count gives the same eligibility result. The four
`derived_changed` cases were `DiagnosticTest.cpp` at judgments 2 and 4
(148 direct changes each) and `SourceManagerTest.cpp` at judgments 3
and 4 (230 each).

The stored direct-change locations break down as 11,343 `DeclRefExpr`,
3,215 `CXXThisExpr`, 1,704 `IntegerLiteral`, 1,051 declarations,
543 `DependentScopeDeclRefExpr`, 299 `UnresolvedLookupExpr`,
182 `CXXNullPtrLiteralExpr` and 14 `ImplicitCastExpr`. These tags locate
the first difference. They do not uniquely identify a changed callee,
type, chosen specialization or value. The retained rows support the
direct-versus-derived distinction. They cannot give counts for those four
subtypes. For instance, at judgment 2, 35 readers each cited direct
`DeclRefExpr` changes at `llvm/Support/ErrorOr.h:184` and `:266`.
