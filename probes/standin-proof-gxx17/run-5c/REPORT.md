UNLANDED PROOF BRANCH, PARTS UNREVIEWED, HOLDS BY HAND POLICY, SOURCE PREPARED BY HAND AT 27 PLACES.
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 5c uses the same empty branch of LLVM_PREFERRED_TYPE as run 4.

# Run 5c, prepared paths and policy holds

## Result

**221 of 861 owned entities moved (25.7%). No wrong result was
observed.** Slip published 119 changed files after 18 judgments on
nine plans. The stop was `refusal_free`. Wall time for the full run
was 4,330.96 seconds (72 minutes 11 seconds).

**The wide holds persisted.** The 27 supplied paths cleared the
initial ambiguous spellings. Three later judgments accounted for 516
of the 640 stays. J16 held 194 keys after lookup of a dependent base
failed in seven readers. J4 cost 192 after the `StringSizerHelper`
finding persisted in a byte-identical header. One of J4's reach
holds separated an OpenMP function from its enums, leading to 130
more holds at J6. These are measured costs under the prepared source
and policy. The tool did not produce the hand edits or select the
initial policy.

### Independent check against the prepared tree

I applied the 1,234,665-byte patch to a fresh copy of the prepared
tree with zero fuzz. No hunk needed an offset. All 119 files matched
the judged overlay byte for byte, including the two generated files
`AttrHasAttributeImpl.inc` and `AttrParsedAttrKinds.inc`. Patch SHA-256
`6fd408d445940baa0f44a25997e78918c1812aec73f08743890ddf39f054c5db`.

I removed the target objects, compiled all 104 commands with g++ 13,
rebuilt the clangSupport, clangBasic and clangLex archives and linked
BasicTests. The test listing and all 84 individual statuses matched
the prepared reference. **81 passed, three skipped, none failed.**

### What the compiler comparison settled

The final plan touched inputs of 63 readers. All 63 comparisons
returned equal code. Records decided 45 of these readers and the
compiler comparison decided the other 18. The remaining 41 of 104
readers read no changed file. DiagnosticIDs.cpp, earlier unconfirmed
because the compiler emitted nothing written with a moved name,
ended unchanged.

In the 18 compiler decisions, 50 differing rows were released.

| Row | `compiled_here` | `not_known_compiled` |
|---|---:|---:|
| `derived_indeterminate` | 22 | 10 |
| `changed` | 0 | 18 |

The 18 `changed` rows are one per reader for the same constructor,
`SearchDirIteratorImpl` at HeaderSearch.h:231. Its written initializer
is unchanged. Its row still differs. The 22 `compiled_here` rows are
nine each in ModuleMap.cpp and LiteralSupport.cpp, and four in
HeaderSearch.cpp. This classification records evidence in that
reader. Further places may exist. Equal code covers the tested build
commands, macros and instantiations. The rebuild and tests cannot
establish equivalence for every possible client.

Compiler comparison took 132.85 seconds of wall time (3.07%) and
374.88 compiler CPU seconds. Across the run the wrapper recorded 508
assembly requests through J18. Peak sampled pool use by the runtime
guard was 12.19 GiB with no OOM kill. The [guard notes](NOTES.md#memory-admission-and-monitoring)
give the separate admission and runtime calculations.

## Controlled changes and preparation

This is a decision run from `clang` to the populated `llvm` namespace.
The judged engine used 104 commands, 318 owned paths, the same
compiler mapping and read-only roots as [run 5a](../run-5a/REPORT.md),
the reach trial, four workers and a 40-judgment limit. Each trial and
the full run used a fresh store. The [policy](holds.policy) retains
the same entities as [run 5b](../run-5b/NOTES.md). Moving the tree
changed the three anonymous OpenCL keys. I matched the ordered
members of the byte-identical header and checked that all 62 intended
owned keys matched in the new tree.

The 5b plan replaced the outer namespace `clang` with `llvm` but kept
the inner opening. To retain a declaration it closed both namespaces
and reopened the old pair around the declaration, then reopened the
destination pair. This left empty `llvm::tok` and `llvm::diag` blocks
even with every owned member of both families held. The map claims
at DependencyDirectivesScanner.h:23 and DiagnosticIDs.h:23 and the
[six image locations](../run-5b/NOTES.md#how-the-empty-blocks-survive)
show the effect.

### Trials

* With five supplied paths, plan 1 proposed 755. At J2,
  IdentifierTable.cpp cleared. DependencyDirectivesScanner.cpp and
  DiagnosticTest.cpp still had 14 and seven ambiguous sites,
  respectively. DiagnosticIDs.cpp had a finding. The trial ended
  after 756.99 seconds.
* With all 27 supplied paths, plan 1 still proposed 755. At J2,
  103 of 104 readers passed, including 82 by compiler decision.
  DiagnosticIDs.cpp was the only refusal. Neither judgment had a
  refuted site with zero candidates. This trial took 764.55 seconds.

The latter reader had one unit-attributed `Changed` finding for
`StringSizerHelper` at AllDiagnostics.h:31:38, on the template
declarations. Its other 174 findings had no attributed target. The
image moved the outer namespace and changed the `STR_SIZE` macro
from `clang::StringSizerHelper` to `::llvm::StringSizerHelper`.
The compiler reported no emission written with a moved name.
This does not by itself demonstrate a changed runtime value.

### Initial policy split

| First reason | Direct | S7 | Reach | Total |
|---|---:|---:|---:|---:|
| Printed arguments alone | 29 | 28 | 7 | 64 |
| Four independent names | 4 | 0 | 9 | 13 |
| A. TargetOptions and three OpenCL keys | 4 | 0 | 0 | 4 |
| B. Five tok and 18 diag keys from run 5a plan 6 | 23 | 0 | 0 | 23 |
| B. CustomDiagInfo, already held by run 5a J10 | 1 | 0 | 0 | 1 |
| C. SanitizerKind | 1 | 0 | 0 | 1 |
| **Total** | **62** | **28** | **16** | **106** |

The original [77 keys and follower chains](../run-5a/REPORT.md#policy-and-followers)
kept their initial rules. The 29 additional policy rows introduced
no further followers. The split attributes the observed stays by
their first cause.

## Final stayers by first cause

The [census](census.tsv) lists each of 640 keys once. All 106
initial keys kept their initial reason. The remaining 534 entered
at the following steps. The 221 published movers and these 640 keys
are disjoint and cover all 861 owned entities.

| Judgment | New stays | First cause | Next plan proposes |
|---|---:|---|---:|
| Initial | 106 | 62 S3 policy, 28 S7 friends, 16 S6 reach | 755 |
| 2 | 1 | S6 finding on `StringSizerHelper` | 754 |
| 4 | 192 | DiagnosticIDs.cpp, 186 S6 inputs, three S7 friends and three S6 reach | 562 |
| 6 | 130 | OpenMPKinds.cpp, all S6 inputs | 432 |
| 8 | 1 | S6 diagnostic, `DarwinTargetInfo` | 431 |
| 10 | 4 | S6 diagnostics, four Darwin target classes | 427 |
| 12 | 1 | S6 diagnostic, `AllocateTarget` | 426 |
| 14 | 11 | S6 main files of target readers | 415 |
| 16 | 194 | S6 inputs of seven target readers | 221 |

By final rule this gives 62 S3 policy keys, 31 S7 friends (19 primary
to dependent and 12 dependent to primary), and 547 S6 pins (510
inputs, 19 reach, 11 main file, six diagnostic and one finding).
The three input unions and the main-file union match the controller's
keys exactly. Overlapping reader counts are never added.

## Why J4 cost 192 keys

**DiagnosticIDs.cpp alone held the inputs.** At J2 one finding
named the moving class `StringSizerHelper` (key `11add06555df…`).
The controller held exactly that class for plan 2. At J4 the same
finding remained, now on a stayer. All 175 findings in the refused
reader were unattributed. There was no diagnostic, and the main file
had no remaining movers. Plan 3 fell from 754 to 562.

* **Source and image.** The J2 image of AllDiagnostics.h changed
  `namespace clang {` at line 30 to `namespace llvm {` and the
  `STR_SIZE` macro body at 39 from `clang::StringSizerHelper` to
  `::llvm::StringSizerHelper`. J4 kept the whole header byte for byte.
  The J4 class name and macro prefix both refer to the source namespace.
  Thirteen of this reader's other inputs still changed.
* **Finding.** The mark on both sides is the plain template parameter
  `FieldType` in `template <size_t SizeOfStr, typename FieldType>`
  at AllDiagnostics.h:31:38. There is no paste. The assertion is
  `static_assert(SizeOfStr <= FieldType(~0U), "Field too small!");`
  at line 33. In J2 and J4 the differing row is `changed` with
  `assertion=true` and `place=site_is_a_class`. Its 342 class holder
  records at line 33 compare equal between the sides in each judgment.
  The declaration digest nevertheless changed from `ab0e5295aa69…`
  to `55679312ae7a…` in J2 and `f7b3fd00afe8…` in J4. Equal holder
  records do not establish equal declarations.
* **Planner.** No site is recorded on the marked token. The macro
  prefix had one proposed candidate at rung 1 in J2, with no
  refutations. In J4 its claim is `keep`, reason `none`, class
  `unedited`, zero candidates, rung 0 and no refutations. The
  unedited site at the assertion's `<` also has zero candidates.
  No failed lookup or rejected full-path spelling is recorded here.
  A single spelling change that would cure this finding is unknown.
* **Cost.** Intersecting the plan 2 movers with this reader's survey
  inputs yields exactly the 186 input pins. Three S7 friends followed,
  `LangOptionsBase` and `CodeGenOptionsBase` via
  `CompilerInvocationBase`, and `IdentifierTable` via `IdentifierInfo`.
  Reach added `isFunctionLocalStringLiteralMacro`,
  `getOpenMPSimpleClauseType` and
  `operator<<(const DiagnosticBuilder &, const PartialDiagnostic &)`.

## Why J6 cost 130 keys

The only reader left in dispute at J6 was `OpenMPKinds.cpp`. J4 had held
`getOpenMPSimpleClauseType` by reach. In plan 3 the function remained in
`clang` but the enums it used had moved. Plan 4 held all 130 remaining
owned movers in this reader's inputs, including the enum below. The
input intersection equals the new pins exactly. The main file itself
had no movers. J7 confirms all 130 as S6 `inputs`. The OpenMP errors
disappeared.

* **First error.** The source and image both expand
  `OPENMP_SCHEDULE_KIND(static)` at OpenMPKinds.def:91. The argument
  supplies the suffix. In OpenMPKinds.cpp:39 the unchanged macro body
  contains `static_cast<unsigned>(OMPC_SCHEDULE_##Name)`. Line 277 also
  pastes this name. The expansion record alone does not distinguish
  the inclusions.
* **Lookup.** At OpenMPKinds.h:21 the image opens `llvm` where the
  source opens `clang`. Lines 30–34 still declare
  `OpenMPScheduleClauseKind` and paste its enumerators. The bare
  `OMPC_SCHEDULE_static` is now undeclared at the use. In contrast,
  the ordinary default at OpenMPKinds.cpp:43 changed from
  `OMPC_SCHEDULE_unknown` to `::llvm::OMPC_SCHEDULE_unknown`.
* **Planner.** The only error location is the expansion [2482,2509).
  The macro name [2482,2502) has a `refuse` claim with reason
  `crossing`, zero candidates, rung 0 and no refutations. There is
  no claim at the paste on either body line. All 88 diagnostic rows
  are `unattributed`, with no target. The judge therefore never
  tested a qualified spelling there.
* **Scope of evidence.** Holding the input set put the enum back with
  its consumer. Qualifying the generated name at its use would target
  the moved enumerator. Neither that change nor an isolated enum hold
  was tried, so a single sufficient cure for the reader is unknown.
  [All 78 expansion locations](openmp.tsv) share this one cost. Each
  has a zero-candidate macro name and no attributed ladder failure.

## Zero-candidate worklist

The [prepared paths](prepared.tsv) below were supplied before the
run. The run therefore gives no individual cost for these edits. For the live
run I joined each refutation to the written site by path, byte range
and slot. I count the same place once across readers and judgments.
A missing target is separate. In particular, [the 78 OpenMP
expansions](openmp.tsv) each have a zero-candidate macro name but no
target on the generated reference. The J4 finding has no site on its
marked token.

### How the Darwin holds arose

The source and image have the same plain code at all three locations
in lib/Basic/Targets/OSTargets.h. None is a macro argument, macro
body or paste. Each has rung 0 and no attempted spelling to refute.

* **Line 132.** At J7–8 seven readers report undeclared `TargetInfo`
  in `TargetInfo::getLeastIntTypeByWidth(BitWidth, IsSigned)`.
  The claim refuses the spelling with `spell_rejected`, naming
  `DarwinTargetInfo` as subject. J8 holds just that class by S6
  `diagnostic`. The next plan clears this error.
* **Line 123.** With that class back in `clang::targets`, J10
  qualifies its base on line 42 as `llvm::targets::OSTargetInfo<Target>`
  but leaves `return OSTargetInfo<Target>::getExnObjectAlignment();`
  untouched. The seven first diagnostics say “no template named
  'OSTargetInfo'”. The line 123 claim refuses the spelling with
  `spell_rejected`. Qualifying this plain use like the base would
  name the moved template. No such candidate was tested at line 123.
* **Line 46.** The same judgment also has eight secondary diagnostics
  on `getDarwinDefines(Builder, Opts, Triple, this->PlatformName, …)`.
  The unedited target covers only the initial `g`. Each of the seven readers
  lacks a claim there. The four S6 `diagnostic` pins at J10 match
  the frames for `DarwinAArch64TargetInfo` (AArch64.cpp:1652,
  AArch64.h:268), `DarwinARMTargetInfo` (ARM.cpp:1478, ARM.h:303),
  `DarwinI386TargetInfo` and `DarwinX86_64TargetInfo` (X86.h:532
  and 921). Those are image locations. The pins are counted once
  for the judgment. The first diagnostic at line 123 has no such
  frame.

J12 then held `AllocateTarget` by S6 `diagnostic`. Its Targets.cpp
frames are at lines 137 and 202. At J14 both errors remained and the
controller held 11 keys by S6 `file`. OSTargets.cpp contributed four,
Targets.cpp and X86.cpp three each, and M68k.cpp one. The four in
OSTargets.cpp included `getDarwinDefines`. J15 cleared that diagnostic.
The line 123 error remained in AArch64.cpp, ARM.cpp, M68k.cpp,
OSTargets.cpp, PPC.cpp, Targets.cpp and X86.cpp.

### Why J16 cost 194 keys

The seven readers each had a single remaining diagnostic at line
123, with no surviving mover in any of their main files. The J16
image changed `namespace clang {` to `namespace llvm {` at line 17.
Line 18 still opens `targets` and line 21 still declares the
`OSTargetInfo` template. Its declaration now lives in
`llvm::targets`. The derived class stayed in `clang::targets`.
The qualified base at line 42 resolves, but lookup of the bare
template name in the return at line 123 fails. All seven maps
record `refuse` with cause `spell_rejected` and subject
`bd1668a5efe6…` at that token. There is no rung beyond zero.

The controller held [194 distinct keys](j16-inputs.tsv), taking
plan 8 from 415 proposed movers to 221 in plan 9. The overlap is
complete with the Targets.cpp set. Counts of remaining owned movers
in reader inputs were 88 for AArch64.cpp, 90 for ARM.cpp, 81 for
M68k.cpp, 59 for OSTargets.cpp, 86 for PPC.cpp, 194 for Targets.cpp
and 103 for X86.cpp. Those counts cannot be added. The union matches
the 194 new S6 `inputs` pins exactly. J17 confirms the reason for
each key. The template itself stayed, and this error cleared.
Whether changing only the line 123 spelling would have cleared all
seven readers is untested.

### Attributed places with no candidates

| Place in lib/Basic/Targets/OSTargets.h | Name | Class | Cause and claim | Holds charged once |
|---|---|---|---|---|
| 132 | `TargetInfo` | Plain | Undeclared identifier, `spell_rejected` | J8, one S6 diagnostic |
| 46 | `getDarwinDefines` | Plain | Undeclared identifier, unedited, no claim | Frames match four S6 diagnostic pins at J10 and one at J12. The J14 file step below also held this function. |
| 123 | `OSTargetInfo` | Plain | Missing template, `spell_rejected` | J14, 11 S6 file pins shared with line 46. J16, 194 S6 input pins. |

### Full paths supplied by hand

These 27 occurrences form the worklist for full-path candidates.
The three macro edits qualify the prefix outside the paste. The
prepared spelling at DiagnosticTest.cpp:125 is stringized on both
sides. The locations include related names prepared together,
including the ALIAS macro at line 301 and the additional scanner
error at line 620 from the scratch compile.

The table lists the places where a fully qualified spelling was
supplied by hand. The scanner and test import both clang and llvm.
Each row is one occurrence. The two at line 547 are distinct.

| File and line | Original | Prepared | Class |
|---|---|---|---|
| lib/Basic/IdentifierTable.cpp:298 | `tok::kw_ ## NAME` | `::clang::tok::kw_ ## NAME` | Macro body |
| lib/Basic/IdentifierTable.cpp:301 | `tok::kw_ ## TOK` | `::clang::tok::kw_ ## TOK` | Macro body |
| lib/Basic/IdentifierTable.cpp:336 | `tok::kw_##NAME` | `::clang::tok::kw_##NAME` | Macro body |
| lib/Lex/DependencyDirectivesScanner.cpp:127 | `tok::TokenKind` | `::clang::tok::TokenKind` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:500 | `tok::eof` | `::clang::tok::eof` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:503 | `diag::err_dep_source_scanner_missing_semi_after_at_import` | `::clang::diag::err_dep_source_scanner_missing_semi_after_at_import` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:504 | `tok::semi` | `::clang::tok::semi` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:513 | `diag::err_dep_source_scanner_unexpected_tokens_at_import` | `::clang::diag::err_dep_source_scanner_unexpected_tokens_at_import` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:547 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:547 | `tok::eof` | `::clang::tok::eof` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:580 | `tok::raw_identifier` | `::clang::tok::raw_identifier` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:581 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:606 | `tok::TokenKind` | `::clang::tok::TokenKind` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:619 | `tok::isStringLiteral` | `::clang::tok::isStringLiteral` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:620 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:697 | `tok::l_paren` | `::clang::tok::l_paren` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:702 | `tok::r_paren` | `::clang::tok::r_paren` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:866 | `tok::hashhash` | `::clang::tok::hashhash` | Plain name under two directives |
| lib/Lex/DependencyDirectivesScanner.cpp:916 | `tok::eod` | `::clang::tok::eod` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:41 | `diag::err_target_unknown_triple` | `::clang::diag::err_target_unknown_triple` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:44 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:48 | `diag::warn_mt_message` | `::clang::diag::warn_mt_message` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:69 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:73 | `diag::warn_mt_message` | `::clang::diag::warn_mt_message` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:116 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Plain name under two directives |
| unittests/Basic/DiagnosticTest.cpp:125 | `diag::err_cannot_open_file` | `::clang::diag::err_cannot_open_file` | Stringized argument |
| unittests/Basic/DiagnosticTest.cpp:148 | `diag::pp_hash_warning` | `::clang::diag::pp_hash_warning` | Plain name under two directives |

I rebuilt the three touched files with the build's g++ 13 commands,
recreated the archives, linked BasicTests and compared the listing
and per-test outcomes against the original reference. Both prepared
versions matched, with 81 passes, three skips and zero failures.
The scratch J2 image also passed syntax checking for all three
files after the additional qualifications.

## Judgment trace

A plan can be judged more than once as the engine tries alternate
spellings. Each row partitions the 104 readers before compiled
comparison into verified, accepted by outcome, rejected and parse
failed. A rejection here can still be resolved by comparing emitted
code. Ladder refutations count distinct readers with a recorded
refutation. Sets-only counts rows across readers. The [per-judgment
data](judgments.json) also give the elapsed intervals and counters.
The first interval includes the survey.

| J | Plan | Proposed | Verified | By outcome | Rejected | Parse failed | Ladder refutations (readers) | Sets-only rows |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 755 | 2 | 16 | 53 | 33 | 34 | 6801 |
| 2 | 1 | 755 | 4 | 17 | 83 | 0 | 1 | 7717 |
| 3 | 2 | 754 | 2 | 16 | 53 | 33 | 34 | 6801 |
| 4 | 2 | 754 | 4 | 17 | 83 | 0 | 1 | 7717 |
| 5 | 3 | 562 | 2 | 39 | 29 | 34 | 34 | 144 |
| 6 | 3 | 562 | 4 | 40 | 59 | 1 | 1 | 355 |
| 7 | 4 | 432 | 2 | 50 | 18 | 34 | 34 | 21 |
| 8 | 4 | 432 | 4 | 69 | 24 | 7 | 7 | 42 |
| 9 | 5 | 431 | 2 | 50 | 18 | 34 | 34 | 21 |
| 10 | 5 | 431 | 4 | 69 | 24 | 7 | 7 | 42 |
| 11 | 6 | 427 | 2 | 50 | 18 | 34 | 34 | 21 |
| 12 | 6 | 427 | 4 | 69 | 24 | 7 | 7 | 42 |
| 13 | 7 | 426 | 2 | 58 | 20 | 24 | 24 | 29 |
| 14 | 7 | 426 | 4 | 69 | 24 | 7 | 7 | 42 |
| 15 | 8 | 415 | 2 | 58 | 20 | 24 | 24 | 29 |
| 16 | 8 | 415 | 4 | 69 | 24 | 7 | 7 | 42 |
| 17 | 9 | 221 | 2 | 80 | 17 | 5 | 5 | 17 |
| 18 | 9 | 221 | 4 | 82 | 18 | 0 | 0 | 18 |
