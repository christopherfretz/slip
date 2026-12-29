# Full-destination stand-in at GNU++23

KIT v0.7 TOOL (`4f38b9eee755`, UNLANDED, PARTS UNREVIEWED), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`.

## Result

**226 of 861 owned entities moved (26.2%). The independent check found
zero wrong results.** The tool published a 106-file patch with
`stop_reason = refusal_free` after 30 judgments on 15 plans. The two
largest losses came from holding the inputs of refused readers. Together
those steps kept 540 of the 635 stayers in place.

The original patch is 515,283 bytes, SHA-256
`fac2c29c78f0ba994652cb32092d261aaa0245606508b39018fc168a28cfad19`.
The [judgment log](judgments.json) gives the proposed moves, verify counts,
refutations and subsequent holds. Each plan had two judgments. The even
judgments include the final reader counts after compiled comparison.
The plans proposed 861, 858, 820, 818, 817, 816, 815, 814, 328, 327, 323,
322, 305, 281 and 226 owned moves. I counted distinct owned keys, including
the positional keys.

## Independent build and tests

I copied the stand-in source and build trees twice and applied the patch
to the second copy without fuzz or offsets. All 106 edited files matched
the judged overlay byte for byte. I rebuilt the objects and linked the
three archives and test executable separately on both sides.

| GNU++23 tree | Commands rebuilt | Linked | Passed | Skipped | Failed |
|---|---:|---|---:|---:|---:|
| Source | 104/104 | Yes | 81 | 3 | 0 |
| Image | 104/104 | Yes | 81 | 3 | 0 |

The BasicTests lists and outcomes matched by name. A wrong result here
means a published image that fails to build, link or pass where its
source succeeds. This check covers the stand-in closure and these tests.

## Setup and cost

The only change for GNU++23 was the language standard in the database.
The stand-in retained its existing configuration. All 318 owned file
hashes matched before and after. I used no hand policy, source preparation
or previous store. The compiler built all 104 commands. The front end
read libstdc++ 13 (20250514), took and parsed 50 of 50 commands in the
trial, then all 104 in 29.674 seconds with a 455.4 MiB peak. No command
was refused.

Part C used the kit wrapper, four workers, a 9 GiB engine budget and a
40-judgment limit. It exited 0 in 8,683 seconds (2 h 24 min 43 s).
CPU time was 32,422.18 s user and 1,081.01 s system. Maximum process
RSS was 4,398,908 KiB. Pool use was memory.current less inactive file cache. The one-minute samples peaked at **13.77 GiB
of 16 GiB**, 4,200 s into the run between judgments 14 and 15. No g++
compiler process was present at that sample. Combined compiler RSS was
zero. No individual reader compile can be assigned that peak. Sampling
can miss shorter peaks. The 14 GiB guard never stopped the run.

## Short runs and the full run

### Why the first plans shrank

| Judgment | Owned proposals before → after | What stayed and why |
|---|---:|---|
| 2 | 861 → 858 | 41 readers reported a redefinition at `TargetOptions.h:26`. The ownership check found that moving `isASCII(char)` at `CharInfo.h:41` would merge it with the definition at `StringExtras.h:124`. The compiler comparison also held `isValidAsciiIdentifier`. |
| 4 | 858 → 820 | Two findings held `Diagnostic` and `NumericLiteralParser`. Seven functions stayed for lookup reach and 29 declarations followed related declarations. |
| 6 | 820 → 818 | A changed integer literal row in `IdentifierTable.h:230` held `IdentifierInfo`. `IdentifierTable` followed it. The readers were `Diagnostic.cpp`, `LiteralSupport.cpp` and `SourceManagerTest.cpp`. |
| 8 | 818 → 817 | An unnamed namespace hold kept `OpenCLVersionID`. The first error in `OpenCLOptions.cpp` was an undeclared `OCL_C_11P` at `OpenCLExtensions.def:62`. |
| 10 | 817 → 816 | 41 readers could no longer find the type `OpenCLVersionID` at `OpenCLOptions.h:40`. The hold kept `encodeOpenCLVersion`. |
| 12 | 816 → 815 | The same type was missing at `OpenCLOptions.h:62` for 41 readers. The next hold kept `isOpenCLVersionContainedInMask`. |

At judgment 4 the `Changed` rows were implicit casts in `Diagnostic.h:902`
for `Diagnostic.cpp` and `LiteralSupport.h:1221` and `:1322` for
`LiteralSupport.cpp`. The reach holds covered the six comparison operators
on `SourceLocation` and `scanSourceForDependencyDirectives`. Of the 29
followers, 15 stayed with their primary declaration and 14 in the
opposite direction.

### What changed at C++23 in the first plan

KIT v0.7 TOOL (`4f38b9eee755`, UNLANDED, PARTS UNREVIEWED), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++17`, aarch64, level 22, closed world, engine, `-DNDEBUG`.

This comparison uses the GNU++17 short run only. Both short runs started with all 861 owned entities. They used fresh
stores and the same kit, compiler, sources and arguments except for
`-std=gnu++23` versus `-std=gnu++17`. The first two full-run verify readings
and ladder blame matched those of the C++23 short run byte for byte.

| Reader outcome | GNU++17 J1 | GNU++23 J1 | GNU++17 J2 | GNU++23 J2 |
|---|---:|---:|---:|---:|
| Proposed image did not parse | 92 | 92 | 43 | 43 |
| Parsed but verify alone did not accept | 4 | 11 | 40 | 56 |
| Accepted after comparison | 12 | 12 | 58 | 58 |
| Refused by comparison | 0 | 0 | 3 | 3 |
| Could not compile | 0 | 0 | 0 | 0 |

The rows describe successive checks and overlap. I recovered J1 by
reversing the only trial from J2. It improved 46 readers with no
regressions in either run. Both runs ended at the two-judgment budget.
The sets of accepted readers were identical at each judgment.

The new unwaived class was R3 satisfaction, `unaccounted substitution/row-unresolved`.
It accounted for 165 keys in 11 readers at J1 and 2,157 keys in 56
readers at J2. For example, `CodeGenOptions.cpp` has a constraint
satisfaction row in `iterator_concepts.h` for
`std::ranges::__cust_imove::__adl_imove<const std::_Bit_iterator &>`
(key prefix `0ce887ddce1b`). The increase in `DerivedIndeterminate`
findings, from 70,873 to 209,845 at J2, came entirely from rows equal
on both sides. There were 56 unequal ones at J2 in each run.
Of the `verify.relaxed.*` counters only `attempts_accepted` increased,
from 69 to 70 at J2. The extra count is in `SourceManager.cpp`.
The counter does not identify the individual attempt.

At J2 the compiler decided 53 readers at GNU++23 and 39 at GNU++17.
It refused the same printed arguments in `CharInfoTest.cpp` (`isDigit`),
`DarwinSDKInfoTest.cpp` (`VersionTuple`) and `DiagnosticTest.cpp`
(`SourceLocation`). No symbol pairing or changed instruction refusal
appeared. The short runs took 664.15 and 493.17 seconds wall time,
respectively.
### Where the largest loss occurred

KIT v0.7 TOOL (`4f38b9eee755`, UNLANDED, PARTS UNREVIEWED), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`.

Judgment 14 kept `clang::diag::CustomDiagInfo` by a file hold after
`DiagnosticIDs.cpp` reported an undeclared `diag`. The
next plan proposed 814 moves. At judgment 16, the next step reduced
that to 328. Of the 486 newly held owned declarations, 485 were held
as inputs and one for lookup reach, `getOpenMPSimpleClauseType`.
The owned stay sets on both sides of this step matched those in run 4
key for key. Run 4 used a different tool and setup.

The three first diagnostics all pointed at unedited text. Locations here
use the judged image. In `DiagnosticIDs.cpp`, the generated
`DiagnosticCommonKinds.inc:6` used `diag::Severity::Error`. The earlier
complaint about an undeclared `diag` became a missing `Severity` in
`clang::diag`. The other two errors were undeclared `tok` in macro bodies,
`tok::kw_ ## NAME` at `IdentifierTable.cpp:298` and `tok::kw_##Spelling`
at `PPMacroExpansion.cpp:1611`. The five readers with findings were
`Diagnostic.cpp`, `DiagnosticTest.cpp`, `LiteralSupport.cpp`,
`PPDirectives.cpp` and `SourceManagerTest.cpp`.

### Accounting for all 540 input holds

I joined each input pin to the files its refusing readers read and the
owned declarations in those files. All eleven reader counts matched the
control trace. The **first listed** column assigns a key once, to the
first reader containing it in the judgment's file list. This is an
accounting convention. Multiple readers can independently cover a key.
The **any** column counts it once per cause and the **only** column
counts keys covered by no other cause.

| First reason on the reader | First listed | Any | Only |
|---|---:|---:|---:|
| J16 changed declaration reference | 440 | 440 | 6 |
| J28 undeclared `OMPC_SCHEDULE_static` | 55 | 55 | 55 |
| J16 undeclared `tok` | 30 | 464 | 30 |
| J16 no `Severity` in `clang::diag` | 13 | 211 | 13 |
| J16 changed printed argument | 2 | 53 | 2 |
| Distinct assigned keys | **540** | | |

For example, 434 keys were inputs both to a reader with a changed
reference and to a reader reporting undeclared `tok`. The count
assigned to a cause therefore does not predict the gain from curing it.
The [485 J16 names](j16-inputs.tsv) and [55 J28 names](j28-inputs.tsv)
list every matching reader for each key. The J28 set is disjoint from
J16. It came entirely from `OpenMPKinds.cpp` at `OpenMPKinds.def:91`.

| J16 reader in trace order | First reason or row | Inputs held | First listed |
|---|---|---:|---:|
| PPDirectives.cpp | Changed `DeclRefExpr`, SetVector.h:296 | 437 | 437 |
| LiteralSupport.cpp | Changed `DeclRefExpr`, TinyPtrVector.h:333 | 432 | 0 |
| PPMacroExpansion.cpp | Undeclared `tok` at line 1611 | 438 | 4 |
| Diagnostic.cpp | Changed `DeclRefExpr`, DenseMap.h:1053 | 267 | 3 |
| DiagnosticIDs.cpp | Missing `Severity`, DiagnosticCommonKinds.inc:6 | 211 | 13 |
| IdentifierTable.cpp | Undeclared `tok` at line 298 | 323 | 26 |
| SourceManagerTest.cpp | Changed `DeclRefExpr`, TinyPtrVector.h:333 | 404 | 0 |
| CharInfoTest.cpp | Printed `isDigit('0')` changed | 51 | 0 |
| DarwinSDKInfoTest.cpp | Printed `VersionTuple(1)` changed | 27 | 2 |
| DiagnosticTest.cpp | Changed `DeclRefExpr`, DenseMap.h:1053 | 183 | 0 |

### Remaining plan changes

| Judgment | Proposed before → after | What stayed and why |
|---|---:|---|
| 18 | 328 → 327 | Seven readers could not find `TargetInfo` at `OSTargets.h:132`. The tool held `DarwinTargetInfo`. |
| 20 | 327 → 323 | `AArch64.cpp`, `ARM.cpp`, `Targets.cpp` and `X86.cpp` could not find `getDarwinDefines` at `OSTargets.h:46`. The Darwin AArch64, ARM, I386 and X86_64 target classes stayed. |
| 22 | 323 → 322 | The same missing function held `AllocateTarget`. The OpenMP diagnostic persisted. |
| 24 | 322 → 305 | Seven readers reported no template named `OSTargetInfo` at `OSTargets.h:123`. File holds kept 11 names across X86, Targets, OSTargets and M68k. Six more names stayed because the comparison had no emitted moved name. |
| 26 | 305 → 281 | The same lack of an emitted moved name in two readers held a shared set of 24 target declarations. |
| 28 | 281 → 226 | The remaining refusal in `OpenMPKinds.cpp` held the 55 inputs above. |
| 30 | 226 → 226 | All 104 readers were accepted. The 14 first diagnostics saying “expected namespace name” at J29 were gone. |

## Stayers and compiler evidence

The census accounts for all 635 stayers. There were 605 direct pins
and 30 followers. The direct pins comprise 540 inputs, 30 unverifiable,
12 file, 9 diagnostic, 8 reach, 3 finding, one emitted-code refusal, one
ownership merge and one unnamed namespace view. Sixteen followers went
from primary to dependent and 14 in the reverse direction.

**No emitted moved name.** Five readers had the reason “the compiler
emits nothing that is written with a moved name” alongside an unaccounted
substitution. At J24, `Preprocessor.cpp` covered six keys including
`MacroExpansion`. `FileManager.cpp` and `FileManagerTest.cpp` each covered
one of those six. At J26, `OSTargets.cpp` and `M68k.cpp` each covered the
same 24 keys, including `AIXTargetInfo`. These 30 holds are separate from
the unnamed namespace view at J8. All five readers ended unchanged.
The three earlier printed-argument refusals also ended unchanged.

**Anonymous symbol.** One earlier instruction refusal was in the anonymous
namespace test body `SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody`
in `SourceManagerTest.cpp`. The `adrp` for the `TrivialModuleLoader` vtable
used x25 on one side and x24 on the other. This reader ended unchanged too.

**Symbol pairing.** The final comparison paired 13 symbols by order.
There were no refusals for unequal numbers, another definition elsewhere,
an undefined symbol or a type descriptor. `named_not_in_text` was 74,209.
None of these counts represents an additional hold.

**Undecided rows.** Before comparison at J30, verify reported 3,228
unwaived `substitution/row-unresolved` satisfaction keys across 99
readers. The final compiler records cover a smaller population. All 56
compared readers had equal code, 48 needed no comparison, and there were
no uncompiled or option-released readers. In the 52 readers decided by
the compiler, 156,713 undecided row occurrences comprised 155,389
`substitution/unaccounted`, **1,295 `substitution/row-unresolved` in
52 readers**, 26 `substitution/unkeyed` in 13 readers and three
`substitution/diverged` in two readers.

Of those rows 156,686 were equal. The other 27 were
`derived_indeterminate` in eight readers, all marked `compiled_here`.
That label describes the recorded compilation place. It gives no claim
about other builds or instantiations. The tool flagged no further
places for those rows. The build and test check above is independent
of the compiler's acceptance.
