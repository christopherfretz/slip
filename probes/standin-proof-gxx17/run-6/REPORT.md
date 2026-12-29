# Full-destination stand-in, run 6

RUN 6 TOOL (`proof/run6` `cc7ecfb5d957`, UNLANDED, SEVEN REVIEWED UNITS, MERGE UNREVIEWED), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`.

**186 of 861 owned entities moved (21.6%). The independent check found
zero wrong results.** The tool moved 40 fewer entities than the
[GNU++23 kit run](../run-cxx23/REPORT.md). It still proposed 804 moves
after J16. Three test readers cost 406 moves at J18. Five readers that
could no longer parse cost another 165 at J35.

| Result | Run 6 | Kit v0.7 |
|---|---:|---:|
| Moved / owned | 186 / 861 | 226 / 861 |
| Stayed | 675 | 635 |
| Wrong observed | 0 | 0 |
| Stop, exit | refusal_free, 0 | refusal_free, 0 |
| Judgments / plans | 37 / 15 | 30 / 15 |
| Changed files | 83 | 106 |
| Patch bytes | 663,560 | 515,283 |
| Wall seconds | 10,776 | 8,683 |
| CPU seconds, user / system | 39,910.25 / 1,399.49 | 32,422.18 / 1,081.01 |
| Maximum process RSS, KiB | 4,178,492 | 4,398,908 |
| Sampled pool peak out of 16 GiB | 13.87 | 13.77 |

Patch SHA-256 `d171b23ffa416508ac758e56c28a14573a85208cbf3cf51fd1e648a9ea5013f6`.

## Independent build and tests

I made fresh source and image copies and applied the published patch
to the image without fuzz or offsets. Every edited file matched the judged
overlay byte for byte. Both runs rebuilt each side independently, linked
clangSupport, clangBasic, clangLex and BasicTests and matched the lists
and results by test name.

| Tree | Commands rebuilt, run 6 / kit | Linked, run 6 / kit | Passed | Skipped | Failed |
|---|---:|---|---:|---:|---:|
| Source | 104 / 104 | yes / yes | 81 / 81 | 3 / 3 | 0 / 0 |
| Image | 104 / 104 | yes / yes | 81 / 81 | 3 / 3 | 0 / 0 |

Wrong means that the published image fails to build, link or pass
where the source succeeds. The check covers this closure and test suite.

## Setup and peak memory

The stand-in kept its existing configuration. All 318 owned files matched
the original hashes at entry. I used fresh stores, no hand policy and no
source preparation. Run 6 used Kiln `4b3c3cae9c1e`, older than the kit's
`10fb7ab215fa` at Slip `4f38b9eee755`. The differences measure the two
tools together with their respective front ends. They cannot isolate the
effect of any single change.

The release build took 151 s. Part A took and parsed all 104 commands
with zero errors or exclusions in 31.96 s at 465 MiB (kit 104, 29.674 s,
455.4 MiB). I called `migrate run` directly with the kit's compiler wrapper,
four workers, a 9 GiB budget, closed world, placement assumptions and
judged control. The judgment limit was 80 instead of the kit's 40.

The minute samples measure memory.current less inactive file cache.
The peak came at 5,340.74 s, 21 s after J17 finished and during J18
verification. The last completed verify store held all 104 J17 shards.
The live processes were the migration driver and four Slip workers.
No reader compiler was running at either peak. The log still ended with
`slip: /usr/bin/g++-13 is g++-13 (Debian 13.3.0-16) 13.3.0`.

| Process | PID | RSS at peak, MiB |
|---|---:|---:|
| migrate run | 3192 | 3,489.2 |
| worker | 41170 | 808.3 |
| worker | 41175 | 680.2 |
| worker | 41181 | 850.3 |
| worker | 41185 | 764.6 |

The pool included 6.59 GiB anonymous, 2.90 GiB active file and 4.37 GiB
kernel memory. Process RSS can include shared pages. The kit peak came
at 4,200 s between J14 and J15, without per-PID samples. Neither run
triggered the guard. Minute samples can miss shorter peaks.

## Proposals and losses

The [judgment log](judgments.json) separates verify from the control
decision after compiled comparison. Each row below gives the distinct
owned proposals at the start of a plan, including positional keys.
The judgment shown chose the hold. A trial can follow that judgment
before the next plan starts.

| Plan | Run 6 | Kit | Run 6 control and loss | Cause and hold |
|---:|---:|---:|---|---|
| 1 | 861 | 861 | J2 −2 | 41 readers reported redefinition of `TargetOptions` at TargetOptions.h:26. Moving `isASCII(char)` at CharInfo.h:41 would merge it with StringExtras.h:124. |
| 2 | 859 | 858 | J4 −38 | Changed implicit casts at Diagnostic.h:902 and LiteralSupport.h:1221,1322 held `Diagnostic` and `NumericLiteralParser`. The six SourceLocation comparisons and `scanSourceForDependencyDirectives` stayed for reach. Another 29 followed related declarations. |
| 3 | 821 | 820 | J8 −2 | A changed IntegerLiteral at IdentifierTable.h:230 held `IdentifierInfo`. `IdentifierTable` followed. |
| 4 | 819 | 818 | J10 −3 | Undeclared `OCL_C_11P` at OpenCLExtensions.def:62 held the unnamed `OpenCLVersionID` view. Refuted names held `isDigit` and `isHexDigit` (Diagnostic.cpp:595, LiteralSupport.cpp:197 and PPDirectives.cpp:1445). |
| 5 | 816 | 817 | J12 −1 | 41 readers lacked `OpenCLVersionID` at OpenCLOptions.h:40. `encodeOpenCLVersion` stayed. |
| 6 | 815 | 816 | J14 −1 | The same type failed at OpenCLOptions.h:62 in 41 readers. `isOpenCLVersionContainedInMask` stayed. |
| 7 | 814 | 815 | J16 −10 | Three test readers had findings as at J18. FileEntryTest.cpp (first row CXXThisExpr, DenseMap.h:1151) held `FileEntryTestHelper` and six test classes. Three declarations followed. |
| 8 | 804 | 814 | J18 −406 | [Three tests](j18-cause.md) still failed. The control held 402 inputs and four more keys for reach. |
| 9 | 398 | 328 | J22 −1 | Seven readers lacked `TargetInfo` at OSTargets.h:132. `DarwinTargetInfo` stayed. |
| 10 | 397 | 327 | J25 −4 | The unchanged call to `getDarwinDefines` at OSTargets.h:46 failed in four readers. The Darwin AArch64, ARM, I386 and X86_64 target classes stayed. |
| 11 | 393 | 323 | J28 −1 | The same call held `AllocateTarget`. |
| 12 | 392 | 322 | J31 −35 | Refuted names held 11 anonymous diagnostic enums and 24 OpenMP declarations. Examples include the pasted ANALYSIS count at DiagnosticIDs.cpp:253 and `OMPC_ADJUST_ARGS_need_device_ptr` at OpenMPKinds.def:203. |
| 13 | 357 | 305 | J33 −6 | The Darwin call still failed. X86.cpp and Targets.cpp held `BuiltinInfoX86`, `GCCRegNames`, `AddlRegNames`, `defineCPUMacros`, `DefineStd` and `addCygMingDefines`. |
| 14 | 351 | 281 | J35 −165 | [Five parse failures](j35-cause.md) held 162 target inputs and three disjoint diagnostic inputs. |
| 15 | 186 | 226 | J37 −0 | All 104 readers accepted. |

### Late trials of names that kept their spelling

Seven judgments beyond the normal two per plan went to these trials
and their rollback (kit zero). Six tried new spellings and one restored
a spelling. The site comparisons distinguish a retained trial from a
confirmed binding.

* J5 and J6 tried rungs 1 and 2 at the same five sites in Diagnostic.cpp
  and LiteralSupport.cpp. Both trials refuted all three `isHexDigit` and
  both `isDigit` sites. The control used J4.
* J21 stepped `std::size` in DiagnosticIDs.cpp to rung 2. J22 restored
  its original spelling. The error on `size` persisted. J21 also stepped
  six DiagnosticTest.cpp sites to rung 1. Three used `diag::err_cannot_open_file`,
  two `diag::warn_mt_message` and one `diag::err_target_unknown_triple`.
* **The same six rungs were offered again** at J25, J28 and J31 after
  being retained in the J22 control. All four controls still refused
  DiagnosticTest.cpp for ambiguous `diag`. The sites say `blinded`, so
  these are repeated retained offers, with no confirmed late binding
  shown to have been offered again.

## Stays and attribution

| Owned keys by reason | Run 6 | Kit |
|---|---:|---:|
| inputs | 567 | 540 |
| refuted_name | 37 | 0 |
| file | 13 | 12 |
| reach | 11 | 8 |
| diagnostic | 9 | 9 |
| finding | 3 | 3 |
| ownership_merge | 1 | 1 |
| unnamed_view | 1 | 1 |
| gate_files | 0 | 0 |
| emitted | 0 | 1 |
| unverifiable | 0 | 30 |
| **S6 pins** | **642** | **605** |
| S7 primary to dependent | 17 | 16 |
| S7 dependent to primary | 16 | 14 |
| **All stays** | **675** | **635** |

There were no `gate_files` names. Across all judgments 1,287 diagnostic
refutations had `via: refused_place` (kit zero), counting repeated
occurrences. For example, J19 reported “use of undeclared identifier
'NUM_BUILTIN_ANALYSIS_DIAGNOSTICS'” in DiagnosticIDs.cpp at byte 10196.
Neither run recorded `via: refused_place_ambiguous`, so there is no example.

### Input holds by first reason

I joined each held key to its refusing readers' inputs. First listed
assigns it once to the first matching reader in trace order. Any counts
a key once per cause, and only counts keys covered by no other cause.
The columns show run 6 and kit separately. Causes refer to the reader's
first recorded finding or diagnostic. Several readers can share a key.

| Reason | First listed | Any | Only | Kit first listed | Kit any | Kit only |
|---|---:|---:|---:|---:|---:|---:|
| J18 Changed (two declaration references and one this expression) | 402 | 402 | 402 | 0 | 0 | 0 |
| J35 undeclared `getDarwinDefines` | 162 | 162 | 162 | 0 | 0 | 0 |
| J35 missing `NUM_BUILTIN_INSTALLAPI_DIAGNOSTICS` in `clang::diag` | 3 | 3 | 3 | 0 | 0 | 0 |
| Kit J16 changed declaration reference | 0 | 0 | 0 | 440 | 440 | 6 |
| Kit J28 undeclared `OMPC_SCHEDULE_static` | 0 | 0 | 0 | 55 | 55 | 55 |
| Kit J16 undeclared `tok` | 0 | 0 | 0 | 30 | 464 | 30 |
| Kit J16 missing `Severity` in `clang::diag` | 0 | 0 | 0 | 13 | 211 | 13 |
| Kit J16 changed printed argument | 0 | 0 | 0 | 2 | 53 | 2 |
| **Distinct assignments** | **567** | | | **540** | | |

At J18 SourceManagerTest.cpp (Diagnostic.h:1359), FileManagerTest.cpp
(ArrayRef.h:117) and FileEntryTest.cpp (DenseMap.h:1151) covered 401,
81 and 78 inputs, respectively. They added 401, 1 and 0 distinct keys
in that order. All 477 ladder findings lacked an attributed mover.
The [pin table](j18-pins.tsv) and [overlap analysis](J18.md) show the
union and the four reach holds. At J35 X86, AArch64, ARM and Targets
covered 70, 55, 57 and 162 inputs. DiagnosticIDs.cpp:179 added three.
Neither the unedited call nor the pasted enumerator supplied a failed
editable site with a moving subject.

## Final reader decisions and undecided rows

| Reader outcome | Run 6 J37 | Kit J30 |
|---|---:|---:|
| Decided by records alone | **58** | **52** |
| Decided by compiled comparison | **46** | **52** |
| Refused | 0 | 0 |
| Total | 104 | 104 |
| All compiled comparisons, all equal | 50 | 56 |
| No changed file | 54 | 48 |
| Uncompiled / released by option | 0 / 0 | 0 / 0 |

The first two rows partition accepted readers as the driver's summary
line does. In each run the records decided one reader despite an
undecided row, in addition to 57 and 51 with every row decided.
Four readers in each run had a comparison even though the records
already decided them. Before that decision verify alone left 3,228
unwaived `substitution/row-unresolved` satisfaction keys across 99
readers in each run.

Each cell below counts **row occurrences / distinct readers** in the
compiler-decided population. I joined differing keys to the final verify
findings by reader and key and subtracted them from each reader's
cause counts. Equal means equal source and image row records. Reader
counts overlap across causes and between equal and differing columns.

| Substitution cause | All | Equal | Differing | Kit all | Kit equal | Kit differing |
|---|---:|---:|---:|---:|---:|---:|
| unaccounted | 181,829 / 46 | 181,819 / 46 | 10 / 2 | 155,389 / 52 | 155,362 / 52 | 27 / 8 |
| row-unresolved | 1,709 / 46 | 1,709 / 46 | 0 / 0 | 1,295 / 52 | 1,295 / 52 | 0 / 0 |
| unkeyed | 52 / 26 | 52 / 26 | 0 / 0 | 26 / 13 | 26 / 13 | 0 / 0 |
| diverged | 3 / 2 | 3 / 2 | 0 / 0 | 3 / 2 | 3 / 2 | 0 / 0 |
| **Total** | **183,593 / 46** | **183,583 / 46** | **10 / 2** | **156,713 / 52** | **156,686 / 52** | **27 / 8** |

LiteralSupport.cpp had eight differing rows and SourceMgrAdapter.cpp
had two. All differing rows in both runs were `derived_indeterminate`,
marked `compiled_here`, with no further places flagged. That observation
is limited to these builds and instantiations.

### Earlier refusals and final acceptances

* Equal compiled code with no emitted moved name accepted AMDGPU.cpp
  (one reader, kit zero). The kit previously refused FileManager.cpp,
  FileManagerTest.cpp, Preprocessor.cpp, OSTargets.cpp and M68k.cpp
  for lack of such a name. Run 6 had zero such refusals.
* Equal code still left two readers refused on
  `verify.relaxed.found_differs` at J18 (kit zero). FileEntryTest.cpp
  had one row and FileManagerTest.cpp two. [Field comparisons](j18-cause.md)
  show the same printer selected on both sides with one extra dependency
  edge. SourceManagerTest.cpp had zero such rows and failed on emitted
  code, first an x25 to x24 register change, as in the kit. All three
  ended unchanged.
* The final comparison paired two symbols by order (kit 13).
  `named_not_in_text` was 47,990 (kit 74,209). Neither run refused a
  pairing for unequal numbers, another definition, an undefined symbol
  or a type descriptor.

### Changed printed arguments

Accepted counts are distinct changed texts per reader in the final
comparison. Refusals count the first printed-text refusal recorded per
reader during the run. The kit's three refused readers ended unchanged.

| Reader and macro | Accepted | Refused | Kit accepted | Kit refused |
|---|---:|---:|---:|---:|
| CharInfoTest.cpp EXPECT_FALSE | 130 | 0 | 0 | 0 |
| CharInfoTest.cpp EXPECT_TRUE | 92 | 0 | 0 | 1 |
| CharInfoTest.cpp EXPECT_EQ | 20 | 0 | 0 | 0 |
| DarwinSDKInfoTest.cpp ASSERT_FALSE | 1 | 0 | 0 | 0 |
| DarwinSDKInfoTest.cpp EXPECT_FALSE | 1 | 0 | 0 | 0 |
| DarwinSDKInfoTest.cpp EXPECT_EQ | 0 | 0 | 0 | 1 |
| DiagnosticTest.cpp EXPECT_EQ | 0 | 0 | 0 | 1 |
| **Total** | **244** | **0** | **0** | **3** |

The kit refused `isDigit('0')`, `VersionTuple(1)` and `SourceLocation()`,
respectively. A repeated source expression can supply several argument
lines for one recorded text. The macro counts use the matching expression,
including escaped characters, comments and multiline arguments.
