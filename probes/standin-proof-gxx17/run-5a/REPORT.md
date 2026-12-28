UNLANDED PROOF BRANCH, PARTS UNREVIEWED, HOLDS BY HAND POLICY (a decision figure: the tool did not find these holds itself).
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 5a uses the same empty branch of LLVM_PREFERRED_TYPE as run 4.

# Run 5a, initial holds by policy

## Result

**190 of 861 owned entities moved (22.1%). Zero wrong results were
observed.** The tool published after 26 judgments on 13 plans with
`stop_reason = refusal_free`. The 90% threshold was missed. The
initial proposal was 784. The two largest drops were **331 at J12**
and **227 at J24**. Together they account for 558 of 671 final stays.

The first drop came from five readers after the policy split inner
namespaces and separated a macro from its declaration. The second
came from a dependent base name in the target headers and a pasted
OpenMP enumerator. The J12 reach hold on `getOpenMPSimpleClauseType`
left that function behind while its schedule enum still moved.
The [five source and image comparisons](#why-j12-held-the-inputs-of-five-readers)
show why holding just the original reported names did not suffice.

The final count is 47 below [run 3](../run-3/REPORT.md). The macro
setting also changed between runs 3 and 5a, and run 4 ended before
publication. These runs do not isolate the effect of the hand policy.

### Independent check

I applied the original 940,014-byte patch to a fresh copy of the
stand-in with the same emptied macro. All 99 files applied without
offsets or fuzz and matched the judged overlay byte for byte. Two
were owned generated includes, AttrHasAttributeImpl.inc and
AttrParsedAttrKinds.inc. Patch SHA-256
`ab90c96c1ea471fe9e99dfca99b294490190ab159b7f3e61921b76665f7a0834`.

I removed each target object before compiling the 104 commands with
g++ 13, rebuilt the clangSupport, clangBasic and clangLex archives,
linked BasicTests and compared its listing and per-test statuses to
the reference. **104 compiled, link succeeded, 81 passed, three
skipped and zero failed.** The listing and all 84 statuses matched.

At J26 the engine compared 56 readers and got equal code for every
one. The other 48 read no changed file. Of the 56, five needed the
compiler decision. ModuleMap.cpp had 12 `derived_indeterminate` rows,
nine `compiled_here` and three `not_known_compiled`. HeaderSearch.cpp,
PPDirectives.cpp, InitHeaderSearch.cpp and SourceManagerTest.cpp had
one `not_known_compiled` row each. `compiled_here` records evidence
of compilation in that reader. Further places may exist. Equal code
covers these commands, macros and instantiations.

### Final stayers

All 77 initial keys remained through publication. **64 entered only
because of printed arguments and 13 came from the four independent
names**, including followers on each side. The other 594 are
partitioned by first cause below. These are observed reasons for
staying. The number that would move if changed text were accepted
is unknown.

| Final rule | Owned keys | Detail |
|---|---:|---|
| S3 policy | 33 | All requested owned keys matched |
| S7 friends | 31 | 20 primary to dependent, 11 dependent to primary |
| S6 inputs | 554 | 327 at J12 and 227 at J24 |
| S6 main file | 22 | 11 each at J10 and J22 |
| S6 reach | 20 | 16 initially, one at J10 and three at J12 |
| S6 diagnostic | 9 | Three before J10 and six after J14 |
| S6 unnamed view | 1 | OpenCLVersionID |
| S6 finding | 1 | SearchDirIteratorImpl |
| **Total** | **671** | **33 S3, 31 S7 and 607 S6** |

## Holds beyond the policy, by first cause

The [census](census.tsv) assigns each owned key once, on its first
appearance in a plan's stay list. Judgment numbers identify the step
that caused the next plan. The groups below exclude all 77 initial
keys. Where several diagnostics remain together, the recorded rule
and the set of held keys give the size of the step. A held key need
not itself contain the failing spelling.

| Judgment | First cause | Owned keys | What the controller held |
|---|---|---:|---|
| 2 | Destination collision | 1 | 41 readers reported a redefinition of `TargetOptions`. The controller held that class. |
| 4, 6, 8 | OpenCL enum visibility | 3 | J4 lost `OCL_C_11P`, leading to an unnamed-view pin on `OpenCLVersionID`. After that, 41 readers reported an unknown `OpenCLVersionID` at each step. J6 held `encodeOpenCLVersion` and J8 held `isOpenCLVersionContainedInMask`. |
| 10 | Missing `SanitizerKind` | 11 | Ten main-file keys in Sanitizers.cpp and one reach follower, `expandSanitizerGroups`. |
| 10 | Missing DRIVER count | 1 | DiagnosticIDs.cpp supplied `diag::CustomDiagInfo`. The other three readers supplied zero plan 5 movers in their main files. |
| 12 | Same five first errors, now across inputs | 331 | 327 input keys, three reach followers and one S7 friend. The overlapping reader sets are detailed below. |
| 14 | Changed constructor in HeaderSearch.h | 3 | PPCaching.cpp, MacroArgs.cpp and PreprocessorLexer.cpp reported the same `SearchDirIteratorImpl` constructor (key `9996a7c1a55d…`). One finding pin held its class. The S7 chain added `HeaderSearch` and then `DirectoryLookup`. |
| 16 | Undeclared `TargetInfo` at OSTargets.h:132 | 1 | Seven readers. The diagnostic pin held `DarwinTargetInfo`. |
| 18 | Darwin specializations | 4 | Seven readers had no `OSTargetInfo` at OSTargets.h:123. Four also failed on `getDarwinDefines` at line 46. Diagnostic pins held the Darwin AArch64, ARM, i386 and x86-64 target classes. |
| 20 | Same Darwin lookup errors | 1 | The next diagnostic pin held `AllocateTarget` in Targets.cpp. |
| 22 | The same seven target readers still failed | 11 | Main files supplied four keys in OSTargets.cpp, three each in Targets.cpp and X86.cpp, and one in M68k.cpp. OpenMPKinds.cpp supplied none. |
| 24 | Dependent base spelling | 172 | Seven target readers still lacked `OSTargetInfo`. The union of their inputs was exactly the set contributed by Targets.cpp. |
| 24 | Pasted OpenMP enumerators | 55 | OpenMPKinds.cpp alone. Its inputs shared no remaining movers with the target readers. |

The [J24 pins](j24-pins.tsv) show all 227 keys by reader. In the
J24 image, OSTargets.h:42 uses the qualified base
`llvm::targets::OSTargetInfo<Target>`, but the return at line 123
still uses `OSTargetInfo<Target>::getExnObjectAlignment()`. The
surrounding `DarwinTargetInfo` stayed at J16 and the base still moved.
The other target readers contributed overlapping sets of 66
(AArch64), 68 (ARM), 59 (M68k), 59 (OSTargets), 64 (PPC) and 81 (X86).

OpenMPKinds.cpp:23 defines `clang::getOpenMPSimpleClauseType`. Line
39 still pastes `OMPC_SCHEDULE_##Name` while line 43 qualifies the
default `::llvm::OMPC_SCHEDULE_unknown`. OpenMPKinds.def:91 supplies
`static`. The pasted `OMPC_SCHEDULE_static` was undeclared there.
The enum in OpenMPKinds.h:30 was in `llvm`. J24 held both the enum
and the target base as part of the two input sets.

## Why J12 held the inputs of five readers

The five first errors survived J10's main-file hold. The
[checkpoint](NOTES.md) gives the exact messages and the
[331 new holds](j12-pins.tsv) give each key's input sets.
The sets overlap, with 327 distinct plan 6 movers. The other four
are three reach pins taking `LangOptions` and the S7 friend
`CodeGenOptionsBase` via `CompilerInvocationBase`. All three reach records
name both `LangOptions` and `LangOptionsBase` as sources.
`tokenIsLikeStringLiteral` also names `Token`. The final control
trace confirms all five input counts given in the checkpoint.

I compared each source with the J12 overlay, its plan 6 claims and
the site's ladder. **All five sites have zero candidates, rung zero
and no refuted spelling.** The judge rejected the reader in each case.
The remedies below follow from where the declarations are in that
image. No corrected image for these five sites was judged, so a pass
after any of these changes is not on record.

**What moved in plan 6.** Of the 15 owned `tok` keys, the five
that went to `llvm::tok` were `NotableIdentifierKind`, `ObjCKeywordKind`,
`OnOffSwitch`, `PPKeywordKind` and `getPPKeywordSpelling`.
`TokenKind` and its nine followers remained in `clang::tok`.
Of 21 owned `diag` keys, `Severity`, the common diagnostic enum and
`CustomDiagInfo` remained in `clang::diag`. The 18 moving to `llvm::diag`
were `Flavor`, `Group`, `kind`, the size and start enums in DiagnosticIDs.h,
the categories enum and the 12 diagnostic enums in the Analysis,
AST, Comment, CrossTU, Driver, Frontend, InstallAPI, Lex, Parse,
Refactoring, Sema and Serialization headers. Those splits explain
why a reader can see two inner namespaces or find the wrong one.

### Sanitizers.cpp:23

Source and image both have
`#define SANITIZER(NAME, ID) constexpr SanitizerMask SanitizerKind::ID;`.
The first expansion is `SANITIZER("address", Address)` at
Sanitizers.def:41. The qualifier is in the **macro body**. Only
`ID` is the substituted name here. No paste touches this definition.
The global scope imports `clang`, where `SanitizerMask` stayed.
Lookup found no `SanitizerKind`. Its declaration is in `llvm`
in Sanitizers.h:131–135. The planner kept the mask and refused
the qualifier as `macro_body`, cause `declarative`, naming the
moving struct. The corresponding qualified spelling is
`::llvm::SanitizerKind::ID`. This case has no split inner namespace.

### IdentifierTable.cpp:298, expansion TokenKinds.def:300

The **macro body** changed from
`AddKeyword(StringRef(#NAME), tok::kw_ ## NAME,` to
`AddKeyword(::clang::StringRef(#NAME), tok::kw_ ## NAME,`.
The `KEYWORD(auto                        , KEYALL)` invocation pastes
`kw_` and the argument `auto`. The prefix `tok` is outside the paste.
The image defines `llvm::IdentifierTable::AddKeywords` at line 295.
In that scope lookup found `llvm::tok` and failed on `kw_auto`,
an enumerator of the retained `clang::tok::TokenKind`.
The qualifier has a `macro_body` refusal with cause `use_unrecorded`
and subject `IdentifierTable`. The targeted spelling is
`::clang::tok::kw_ ## NAME`. Line 301 already qualifies a different
macro that way. The trace gives only an expansion place for this
first error. Line 298 is identified by the moved function and
its include at 313. The other definition at 336 has a kept `tok`
in a global helper and includes the same file at 337.

### DiagnosticIDs.cpp:160, expansion at 168

Both versions of the **macro body** have
`diag::NUM_BUILTIN_##NAME##_DIAGNOSTICS`. Both call
`VALIDATE_DIAG_SIZE(DRIVER)`. Two pastes form the member, leaving
`diag` untouched. The file imports `clang`. Lookup found
`clang::diag`, which has the COMMON count. The DRIVER count moved
with the enum in DiagnosticDriver.h:14–23 to `llvm::diag`. The
planner refused `diag` as `macro_body`, cause `family_split`,
naming the 12 moving diagnostic enums. It qualified the START and
SIZE terms on the next two lines with `::llvm::diag`.
For DRIVER alone the corresponding prefix is `::llvm::diag`.
That single shared-body substitution would break COMMON at line 167.
Of the two proposed remedies, keeping the remaining `diag` family
together would give the shared prefix one owner. A successful trial
of that hold is not on record.

### DependencyDirectivesScanner.cpp:127

Both versions have `isNextTokenOrSkipLine(tok::TokenKind K,` in
**plain code**, with no paste. Lines 29 and 31 import `clang` and
`llvm`. Lookup found both `tok` namespaces, with declarations in the
image of TokenKinds.h:83 and 115. The claim keeps `tok::TokenKind`
with no subjects. Its ladder is `unedited`, comparison `blinded`.
The declaration at TokenKinds.h:25 gives the unambiguous spelling
`::clang::tok::TokenKind`.

### DiagnosticTest.cpp:41

Source and image both have
`Diags.Report(diag::err_target_unknown_triple) << "unknown";` in
**plain code**, with no paste. Lines 16–17 import `llvm` and `clang`.
Lookup found both `diag` namespaces, with declarations at
DiagnosticLex.h:15 and DiagnosticIDs.h:71. The claim keeps the
whole qualified name with no subjects. Its ladder is `unedited`,
comparison `blinded`. DiagnosticCommonKinds.inc:74 is included
in the retained common enum at DiagnosticIDs.h:76. Its spelling is
`::clang::diag::err_target_unknown_triple`.

## Policy and followers

The migration is from `clang` to the populated `llvm` namespace. I used
the same source and generated files, all 104 compile commands, 318
owned paths, read-only roots, compiler wrapper, reach trial and four
workers as [run 4](../run-4/REPORT.md). The two-judgment trial and
40-judgment run each had a fresh store. The only policy change from
run 4 was adding 29 `stay` entries to the [policy](holds.policy). The original
`moves clang::PreprocessedEntity` remained in place.

**Plan 1 proposed 784 of 861 (91.1%).** The 77 initial stays were
33 owned policy keys, 28 S7 followers, 16 reach followers and zero
physical friend followers. Two additional using shadows are outside
the 861. The comparison below attributes keys by how they entered
this first plan. It does not measure the gain from accepting changed
strings. Without the policy, some of those keys could stay for other
reasons. For example, the old `isASCII(char)` collides with the
destination and the J4 findings in [run 3](../run-4/BEHIND.md)
already held much of the same friend group.

| Why held from the start | Hand-held | S7 | Reach | Total owned |
|---|---:|---:|---:|---:|
| Callees `isDigit`, `isHexDigit` | 2 | 0 | 0 | 2 |
| `tok::TokenKind` | 1 | 0 | 9 | 10 |
| `diag::Severity` | 1 | 0 | 0 | 1 |
| **Four names independently of printing** | **4** | **0** | **9** | **13** |
| Remaining 17 CharInfo names including overloads | 21 | 0 | 0 | 21 |
| `SourceLocation` and `Lexer` together | 2 | 28 | 7 | 37 |
| Common diagnostic enum, SourceRange, ContentCache, StringRef, VersionTuple and DarwinSDKInfo | 6 | 0 | 0 | 6 |
| **Only the printed arguments motivated these policy rows** | **29** | **28** | **7** | **64** |

The two digit callees and TokenKind also occur in printed arguments.
I counted each once, on the four-name side. All **19** CharInfo
function names together cover 23 keys. The 17 other names alone
account for 21. All CharInfo keys have zero followers.

### Why two names account for 37

The recorded `via` chains give 20 S7 followers to `SourceLocation`
and eight to `Lexer`. The six free SourceLocation comparisons and
the scanner reached through `DiagnosticsEngine` make seven more
on the SourceLocation chain. The disjoint totals including their
roots are 28 and 9. But a traversal of the survey primary links in
both directions from **either** root reaches the same 30 owned
entities, including both roots. Dropping just one policy entry
leaves the other to hold the same component. Neither `SourceRange`
nor `TokenKind` belongs to it.

The nine reach followers of `tok::TokenKind` are `getKeywordSpelling`,
`getPunctuatorSpelling`, `getTokenName`, `isAnnotation`,
`isAnyIdentifier`, `isLiteral`, `isPragmaAnnotation`,
`isRegularKeywordAttribute` and `isStringLiteral` in `tok`.
Every other policy name has zero owned followers.

### Where the hand-held names came from

I checked the four test readers across 26 completed judgments of
run 3 and 19 of run 4. The evidence is the changed text pairs in
`Accepted.texts`, the spelling differences in the stored images and
the map claims. One compiler refusal names only its first change.
A test can also have changed arguments while its ladder records a
finding. The names in these four readers were matched by argument location, without
counting unrelated edits elsewhere in those test files.

* `DiagnosticTest.cpp:124` changed `SourceLocation()` in J2 and J4.
  Line 125 changed `diag::err_cannot_open_file`. The policy names its
  **whole anonymous enum** by
  `@9a32ff0150ace25fe7d2a3853f88b3d008202d0e0b01db5146f37191d034e5ea`.
  This is a single owned key. The display name alone would not
  distinguish the other anonymous enums.
* `SourceManagerTest.cpp:152–154,501–504` changed enumerators of
  `tok::TokenKind`. The policy holds their enum. Lines 214, 219 and
  221 changed `Lexer::getSpelling` in J3 and J4, hence the class
  `Lexer`. Lines 334–340 name `SourceRange`. Lines 345–379 name
  `SrcMgr::ContentCache` and, starting at 351, `StringRef`.
* `DarwinSDKInfoTest.cpp:24` names `VersionTuple`. Lines 70, 77,
  185 and 187 name `DarwinSDKInfo` inside assertions. The two
  `using` declarations for `VersionTuple` and `StringRef` in
  Basic/LLVM.h each hold one owned key and one unowned shadow.
* The independent diagnostic subjects were `diag::Severity`
  at DiagnosticCommonKinds.inc:6 and `tok::TokenKind` at the
  pastes in PPMacroExpansion.cpp:1611 and IdentifierTable.cpp:336.
  The independent call subjects include Diagnostic.cpp:902 for
  `isDigit` and LiteralSupport.cpp:1221,1322 for `isHexDigit`.
* Each name below binds every owned overload. Line 43 onward uses
  the `char` overload of `isASCII`. Its three other overloads stay
  by the all-overloads policy. The two `isAsciiIdentifierContinue`
  overloads both occur in the test.

| Name in CharInfoTest.cpp | Owned units | Lines with changed arguments |
|---|---:|---|
| `isASCII` | 4 | 43–50 |
| `isAsciiIdentifierStart` | 1 | 54–58, 60–63, 65–66, 68–70 |
| `isAsciiIdentifierContinue` | 2 | 74–78, 80–83, 85–86, 88–90 |
| `isHorizontalWhitespace` | 1 | 94–100, 102–105, 107–108, 110–112 |
| `isVerticalWhitespace` | 1 | 116–122, 124–127, 129–130, 132–134 |
| `isWhitespace` | 1 | 138–144, 146–149, 151–152, 154–156 |
| `isDigit` | 1 | 160–161, 163–164, 166–167, 169–170, 172–173, 175–177 |
| `isHexDigit` | 1 | 181–182, 184–185, 187–188, 190–191, 193–194, 196–198 |
| `isLetter` | 1 | 202–203, 205–206, 208–209, 211–212, 214–216, 218–220 |
| `isLowercase` | 1 | 224–225, 227–228, 230–231, 233–234, 236–238, 240–242 |
| `isUppercase` | 1 | 246–247, 249–250, 252–253, 255–256, 258–260, 262–264 |
| `isAlphanumeric` | 1 | 268–269, 271–272, 274–275, 277–278, 280–282, 284–286 |
| `isPunctuation` | 1 | 290–291, 293–294, 296–297, 299–300, 302–303, 305–307, 309–311 |
| `isPrintable` | 1 | 315–316, 318–319, 321–322, 324–325, 327–328, 330–333, 335–337 |
| `isPreprocessingNumberBody` | 1 | 341–342, 344–345, 347–350, 352–354, 356–358 |
| `isRawStringDelimBody` | 1 | 362–363, 365–366, 368–371, 373–375, 377–379 |
| `toLowercase` | 1 | 383–384, 386–387, 389–390, 392–393, 395–396 |
| `toUppercase` | 1 | 400–401, 403–404, 406–407, 409–410, 412–413 |
| `isValidAsciiIdentifier` | 1 | 417, 420–427, 429–434, 437–444, 446–451, 454–461, 463–468, 471–478, 480–485, 488–495, 497–502 |

## Plans and judgments

The two-judgment trial stopped at its budget after 616.45 seconds.
The trial and the long run had identical initial stay rows after
excluding abandoned proposals. In the trial 58 readers passed, 38
by compiler decision. The remaining 46 were refused before comparison.

The [judgments](judgments.json) give the long run's counts.
Verified, by outcome, rejected and parse failed partition each
judgment's 104 verify shards before compiler comparison. Ladder
refutations count distinct readers. A rejected shard with no ladder
refutation alone does not establish compiler acceptance. Sets-only
counts rows. Each plan got two judgments. Proposed counts subtract
the owned stays from 861.

| J | Plan | Proposed | Verified | By outcome | Rejected | Parse failed | Ladder refutations (readers) | Sets-only rows |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 784 | 1 | 15 | 37 | 51 | 51 | 4766 |
| 2 | 1 | 784 | 4 | 16 | 38 | 46 | 46 | 4966 |
| 3 | 2 | 783 | 1 | 15 | 49 | 39 | 39 | 6340 |
| 4 | 2 | 783 | 4 | 16 | 78 | 6 | 6 | 7103 |
| 5 | 3 | 782 | 1 | 15 | 37 | 51 | 51 | 4766 |
| 6 | 3 | 782 | 4 | 16 | 38 | 46 | 46 | 4966 |
| 7 | 4 | 781 | 1 | 15 | 37 | 51 | 51 | 4766 |
| 8 | 4 | 781 | 4 | 16 | 38 | 46 | 46 | 4966 |
| 9 | 5 | 780 | 1 | 15 | 50 | 38 | 38 | 6438 |
| 10 | 5 | 780 | 4 | 16 | 79 | 5 | 5 | 7201 |
| 11 | 6 | 768 | 1 | 15 | 50 | 38 | 38 | 6438 |
| 12 | 6 | 768 | 4 | 16 | 79 | 5 | 5 | 7201 |
| 13 | 7 | 437 | 2 | 51 | 18 | 33 | 36 | 21 |
| 14 | 7 | 437 | 4 | 68 | 24 | 8 | 11 | 42 |
| 15 | 8 | 434 | 2 | 61 | 8 | 33 | 33 | 10 |
| 16 | 8 | 434 | 4 | 78 | 14 | 8 | 8 | 30 |
| 17 | 9 | 433 | 2 | 61 | 8 | 33 | 33 | 10 |
| 18 | 9 | 433 | 4 | 78 | 14 | 8 | 8 | 30 |
| 19 | 10 | 429 | 2 | 61 | 8 | 33 | 33 | 10 |
| 20 | 10 | 429 | 4 | 78 | 14 | 8 | 8 | 30 |
| 21 | 11 | 428 | 2 | 69 | 10 | 23 | 23 | 18 |
| 22 | 11 | 428 | 4 | 78 | 14 | 8 | 8 | 30 |
| 23 | 12 | 417 | 2 | 69 | 10 | 23 | 23 | 18 |
| 24 | 12 | 417 | 4 | 78 | 14 | 8 | 8 | 30 |
| 25 | 13 | 190 | 2 | 95 | 4 | 3 | 3 | 0 |
| 26 | 13 | 190 | 4 | 95 | 5 | 0 | 0 | 0 |

## Time and memory

The migration took **5,865.83 seconds wall** (1 h 37 min 46 s) and
22,553.10 CPU seconds, 21,845.79 user and 707.31 system. Compiler
comparison used 163.87 seconds wall (2.79%) and 424.63 compiler CPU
seconds. The wrapper recorded 553 assembly invocations through J26.
These costs exclude the trial and independent rebuild.

The sampled pool peak was 13,254 MiB (12.94 GiB), including other
pool work. The coordinator peaked at 3,418 MiB, the largest worker
at 1,281 MiB and the largest compiler at 653 MiB. Peak sampled
aggregate worker and compiler RSS were 2,694 and 1,597 MiB
respectively. The guard did not fire. No OOM was recorded. The run
and independent check both exited zero and released their job slots.
