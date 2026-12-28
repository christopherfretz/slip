UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 4 uses the empty branch of LLVM_PREFERRED_TYPE in the stand-in.

# What follows the input hold

**Two decisions have quite different costs.** Replacing the broad J16
hold alone comes too late to prevent the 52 stays already present in
run 3. Earlier, at J4, two findings put 38 entities on the old side
after friend and lookup propagation. The 24 namespace diagnostics
seen later in run 4 have a working spelling repair and cost **zero**
observed pins. The next plan tries the old spelling again.

This is a reading of the saved [run 3](../run-3/REPORT.md) and
[interrupted run 4](REPORT.md), both on the same 861 owned keys,
moving Basic and its readers from `clang` to populated `llvm`.
I used the stored overlays, map and verify shards, per-judgment
ladders and stay explanations. Only run 3 has a final control trace.
J numbers are local to each run. File names below are relative to
the relevant Basic or Lex source, include or test directory, with
`Targets/` for target-specific files. No new run or build.

## 1. Run 4 after 814 became 328

| Judgment | Plan | Proposed | First diagnostics by reader | Distinct diagnostic failure sites |
|---|---:|---:|---|---:|
| 17 | 9 | 328 | 24 namespace, 7 TargetInfo, 1 OpenMP | 31 |
| 18 | 9 | 328 | 7 TargetInfo, 1 OpenMP | 1 |
| 19 | 10 | 327 | 24 namespace, 4 Darwin, 1 OpenMP | 25 |

I counted first diagnostics separately from all refutations. In
`blame::Round::add`, an unedited target enters `failures`, an
unattributed one does not. The ladder JSON omits subjects. I recovered
them from the exact map ranges and the proposal constructors, as in
[the J16 reading](REPORT.md#the-three-first-errors).

### The 24 namespace readers

One cause at 24 distinct written directives. The table gives the
unchanged line in both J17 and J19 and the actual J18 replacement.
The failure is at the name between `namespace` and the semicolon.

| Readers and image lines | J17 and J19 | J18 |
|---|---|---|
| Under `Targets/`, each name ends in `.cpp`. AMDGPU:22, ARC:19, AVR:18, BPF:20, CSKY:16, DirectX:17, Hexagon:20, Lanai:18, Le64:20, LoongArch:21, MSP430:17, Mips:21, NVPTX:21, PNaCl:17, RISCV:23, SPIR:19, Sparc:19, SystemZ:21, TCE:18, VE:19, WebAssembly:21, XCore:19 | `using namespace clang::targets;` | `using namespace ::llvm::targets;` |
| `ExpressionTraits.cpp:16`, `TypeTraits.cpp:17` | `using namespace clang;` | `using namespace ::llvm;` |

The plan moved the openings visible before those uses. For example,
`WebAssembly.h:21–22` and `Targets.h:23–24` open `llvm::targets`.
Each of the 22 reads a changed target header of its own name.
Both trait headers open `llvm` at line 19 and the definitions of
`getTraitName` and `getTraitSpelling` use `llvm::`. In the target
readers the enclosing `clang` can still exist. It is the nested
`targets` that is missing there. The old path lacks a visible opening
at each failing point. No global emptying of `clang` follows from this.
There is no single declaration whose move decides all the sites.

* At each of the 24 names, the map has **no claim**, hence no stance,
  reason text or map candidates. The survey separately saves the
  written directive, name range and content key in
  `slip_refactor/src/relocate/wrap.rs::write_directives`.
* In `slip_cli/src/migrate_run/sweep/directives.rs`,
  `Projection::directive_diagnostics` maps the diagnostic back to
  the kept directive. `replacement` checks old and new openings in
  that reader. `offer_nominations` gives it exactly one candidate,
  class `proposed`, comparison `reader`. Its only subject is the
  **directive's content key**. The unit list is empty.
* J17 and J19 show rung 0, blame `unedited`, all 24 sites in
  `failures`. J18 shows rung 1 and zero namespace errors. Six other
  readers at J17 had the same error **after** their TargetInfo error,
  at AArch64:27, ARM:23, OSTargets:17, PPC:19, X86:109 and
  `Targets.cpp:760`. They account for six additional sites at J17.
  Those secondary errors are absent at J18 and J19.

A reusable nomination would need the earlier-opening check again on
the new image. Blind reuse could be wrong when both paths now exist.
J19 shows a repeated repair opportunity. The restart cut off J20.

### The Darwin readers

At J17 and J18, `TargetInfo` was already held by J16 inputs
(`a1bf00cf`). The moving `DarwinTargetInfo` still used
`TargetInfo::getLeastIntTypeByWidth(BitWidth, IsSigned)` in
`Targets/OSTargets.h:132`. Seven readers failed there. The claim
refused the qualifier with `spell_rejected: dependent_member_qualifier`,
zero candidates and subject `DarwinTargetInfo`. J18 added exactly
that **one unit** (`00cb9282`, diagnostic), no file hold. This follows
from the pin round and the difference of the two stay sets. The
serialized stay row itself is unavailable.

At J19 the header opens `llvm::targets` at lines 17–18 and declares
`getDarwinDefines` there at 37. At 41 the image switches back to
`clang::targets` for the held class. It qualifies the base at 42
but leaves the call at 46 as
`getDarwinDefines(Builder, Opts, Triple, this->PlatformName, …)`.
The helper (`720061a4`) still moves. The same unqualified call fails in
`Targets/AArch64.cpp`, `Targets/ARM.cpp`, `Targets.cpp` and
`Targets/X86.cpp`. Each has **no claim** on the name and no reason
text. The ladder records one shared `unedited` site, original bytes
[1702,1703), image caret 1840, zero candidates, no subject. Four
readers, eight unedited refutations including the repeats, one site
in `failures`. A qualified call to the moved helper is the missing
edit to test. The trace does not establish that it would pass.

### The OpenMP reader

In all three judgments, `OpenMPKinds.cpp` reports undeclared
`OMPC_SCHEDULE_static` at `OpenMPKinds.def:91`,
`OPENMP_SCHEDULE_KIND(static)`. The enum `OpenMPScheduleClauseKind`
(`f3519174`) moves to `llvm` in `OpenMPKinds.h:21,30–34`.
`getOpenMPSimpleClauseType` remains in `clang` (J16 reach pin
`b448c352`). At `OpenMPKinds.cpp:39` the macro still pastes
`OMPC_SCHEDULE_##Name` in a cast. The adjacent ordinary default is
qualified as `::llvm::OMPC_SCHEDULE_unknown`. There is another paste
at 277. The diagnostic records only the expansion, so which inclusion
produced the first error is not known.

The map refuses the macro name [2482,2502) with reason `crossing`,
zero candidates and the enum as subject. No claim covers the pasted
use on either body line. The only diagnostic range is the wider
`Expansion` [2482,2509), with no caret or subject location. Blame
is `unattributed`, target absent, **outside failures**. All 88
unattributed diagnostic rows per judgment come from this reader.
A usable repair needs a location for the generated reference and
a consistent qualification at its use, or a hold on its enum.

**Cost through the cutoff.** The directive edits and OpenMP error
contributed no observed unit or file pin at J18. The one Darwin
class accounts for 328 → 327. J19 was the first judgment of the new
plan. There is no completed subsequent stay decision, so a cost for
the four readers of the same call or the other J19 errors is **not known**.

## 2. S7 follows three friend chains

I joined the fourth column of `stay-explain.13` to the 861 owned keys,
then followed each `via` key to its first non-S7 reason. This excludes
58 unowned keys. **All 31 owned S7 edges are written friends**.
None of these 31 is explained by a specialization or a read-only
declaration.

In `crates/slip_refactor/src/relocate/mod.rs`, `friend_ties_of`
collects the ties from resolved friend declarations. Qualified
bindings are skipped. In the same directory `primaries.rs::collect`
writes the class as primary and the friend as dependent alongside
actual template links. In `crates/slip_reduce/src/fold.rs`,
`fold_from_summary` builds both maps at the `FACT_KIND_PRIMARIES`
arm and propagates stays both ways at the `s7_frontier` loop until
stable. An already held key keeps its earlier reason. A physical
friend definition has its own reason. Each row below gives the
recorded predecessor, which need not be the only edge.

### From Diagnostic at J4, 29 more stays

The first 14 rows follow a **staying friend back to its writing
class** (`dependent_to_primary`). The source column is the friend
declaration inside that class.

| Class kept | Friend already staying | Header and line |
|---|---|---|
| DiagnosticsEngine | Diagnostic | Diagnostic.h:994 |
| Selector | Diagnostic | IdentifierTable.h:967 |
| FileID | ASTWriter | SourceLocation.h:59 |
| OpenCLOptions | ASTWriter | OpenCLOptions.h:184 |
| PreprocessingRecord | ASTWriter | PreprocessingRecord.h:524 |
| SourceLocation | ASTWriter | SourceLocation.h:90 |
| SourceManager | ASTWriter | SourceManager.h:1843 |
| PreprocessedEntity | PreprocessingRecord | PreprocessingRecord.h:92 |
| Preprocessor | ASTReader | Preprocessor.h:702 |
| Lexer | Preprocessor | Lexer.h:79 |
| MacroInfo | Preprocessor | MacroInfo.h:301 |
| ModuleMacro | Preprocessor | MacroInfo.h:515 |
| PreprocessorLexer | Preprocessor | PreprocessorLexer.h:34 |
| TokenLexer | Preprocessor | TokenLexer.h:31 |

The next 15 follow a **staying class to a friend it writes**
(`primary_to_dependent`).

| Friend kept | Class already staying | Header and line |
|---|---|---|
| ASTReader | DiagnosticsEngine | Diagnostic.h:1048 |
| ASTWriter | DiagnosticsEngine | Diagnostic.h:1049 |
| DiagnosticBuilder | DiagnosticsEngine | Diagnostic.h:995 |
| DiagnosticErrorTrap | DiagnosticsEngine | Diagnostic.h:996 |
| DiagnosticIDs | DiagnosticsEngine | Diagnostic.h:997 |
| DiagnosticsTestHelper(DiagnosticsEngine &) | DiagnosticsEngine | Diagnostic.h:553 |
| PartialDiagnostic | DiagnosticsEngine | Diagnostic.h:998 |
| Sema | DiagnosticsEngine | Diagnostic.h:1055 |
| DeclarationName | Selector | IdentifierTable.h:969 |
| SelectorTable | Selector | IdentifierTable.h:968 |
| SourceLocationEncoding | SourceLocation | SourceLocation.h:93 |
| SourceManagerTestHelper | FileID | SourceLocation.h:62 |
| MacroArgs | Preprocessor | Preprocessor.h:703 |
| VAOptDefinitionContext | Preprocessor | Preprocessor.h:138 |
| VariadicMacroScopeGuard | Preprocessor | Preprocessor.h:139 |

So both names in the question are here. The changed call first kept
`Diagnostic`. Its friend declaration kept `DiagnosticsEngine`, which
in turn kept `DiagnosticBuilder`. The latter also names the engine
as a friend at `Diagnostic.h:1272`. To release the component as a
whole, the J4 finding must clear and no other member may require a
stay. To split it, every crossing friend declaration must still bind
the same entity with the same access. Rewriting a qualified friend
requires a suitable prior declaration. A friend that first declares
the entity cannot simply be prefixed with a namespace.

### The two independent roots

| Entity kept | Recorded edge | Condition to move |
|---|---|---|
| IdentifierTable | `IdentifierInfo` writes it as friend at IdentifierTable.h:118, class to friend | Clear the J6 IdentifierInfo finding and move together, or preserve that friendship across the boundary. |
| ModuleMap | It writes `ModuleMapParser` as friend at ModuleMap.h:200, friend to class | Avoid the J14 parser file hold and move together, or preserve the parser binding across the boundary. |

Plan 3 already had 29 owned S7 stays. Plan 4 had 30, plan 8 had
31. In run 4 plan 10 the same 30 predecessors remain, with only
`ModuleMap` missing from S7. It **still stays**. Its key and those
of the parser and two comparisons are among the [J16 input
pins](j16-pins.tsv). Emptying the attribute macro avoided the earlier
ModuleMap file hold but did not save those keys from the later one.

## 3. Run 3's other 38 stays outside inputs and S7

The following is an accounting of the actual final keys. The J16
alternative is to hold only `isDigit`, `isHexDigit`, `tok::TokenKind`
and `diag::Severity` at that step. **Earlier** means already pinned
or tied before J16 and therefore unaffected by changing that step
alone. **Later** means observed only after J16. The four names do
not directly name any later key, but the image that caused those
holds would change. Their survival is not known.

### Earlier, 21 keys plus the 31 S7 followers

| J | Reason and count | What stayed and why |
|---|---|---|
| 2 | diagnostic 1 | `TargetOptions` at Basic/TargetOptions.h:26 would redefine the existing class at llvm/Target/TargetOptions.h:135. |
| 2 | ownership merge 1 | `isASCII(char)` at CharInfo.h:41 met the same signature at llvm/ADT/StringExtras.h:124. Both the ownership merge and a redefinition diagnostic identify it. Counted once. |
| 2 | emitted 1 | `isValidAsciiIdentifier` at CharInfo.h:244. The only reader with a named emitted hold was CharInfoTest.cpp, one named unit and one narrow step. The first reported string change was `isDigit('0')` at line 160 gaining `::llvm::`. The reader also tests the held function at 416 onward. The trace does not say which comparison detail selected this particular key. Holding it did not clear that reader at J4. |
| 4 | finding 1 | `Diagnostic`, Changed `ImplicitCastExpr` at Diagnostic.cpp:902 on `isDigit(DiagStr[0])`. |
| 4 | finding 1 | `NumericLiteralParser`, Changed `ImplicitCastExpr` at LiteralSupport.cpp:1221,1322 on `isHexDigit(*s)` and `isHexDigit(s[1])`. Both findings name one unit. |
| 4 | reach 6 | The six free comparisons of `SourceLocation`, `operator==`, `operator!=`, `operator<`, `operator>`, `operator<=`, `operator>=` at SourceLocation.h:189–208, followed the staying class. |
| 4 | reach 1 | `scanSourceForDependencyDirectives`, DependencyDirectivesScanner.h:117 and .cpp:966, followed `DiagnosticsEngine`. The trace's `from` field names the class. |
| 6 | finding 1 | `IdentifierInfo`, Changed `IntegerLiteral` at IdentifierTable.h:230:53 in the `memcmp` expression. The same row appears in Diagnostic.cpp, LiteralSupport.cpp and SourceManagerTest.cpp. The reason the literal's digest changed is not known. |
| 8 | unnamed view 1 | `OpenCLVersionID` at OpenCLOptions.h:29 moved inside an unnamed namespace under `llvm`. OpenCLOptions.cpp:105 includes OpenCLExtensions.def:62, where `OCL_C_11P` was undeclared. The unnamed-view step held its enum. |
| 10 | diagnostic 1 | `encodeOpenCLVersion` at OpenCLOptions.h:40 lost its return type after the enum stayed in the other unnamed namespace. |
| 12 | diagnostic 1 | `isOpenCLVersionContainedInMask` at OpenCLOptions.h:59–62 lost the same type in the declaration of `Code`. Keeping it with the enum cleared this group. |
| 14 | file 2 | ModuleMap.cpp held `MMToken` at 1448 and `ModuleMapParser` at 1513. The reader failed on `LLVM_PREFERRED_TYPE(tok::TokenKind)` in IdentifierTable.h:121. |
| 14 | file 1 | DiagnosticIDs.cpp held `diag::CustomDiagInfo` at 360. The reader failed on `LLVM_PREFERRED_TYPE(diag::Severity)` at 116. Both file decisions said “expected a type”. |
| 14 | physical friend 2 | `operator==` and `operator!=` on `ModuleMap::KnownHeader` are defined inside the class at ModuleMap.h:166,169. Both follow `ModuleMap` through `friend_first`. Moving separately would require preserving the definitions, access and lookup. |

There is a timing distinction. A rule applied **before J4** to the
two digit functions could affect both findings and their 36 followers.
The source overloads take `unsigned char` (CharInfo.h:114,144) and
the destination already has `char` overloads (StringExtras.h:105,108).
The J4 image retains the unqualified calls. This is a real lookup
hazard, but pinning whole callers is a controller choice. A rule
applied **before J14** to the two enums could affect both file holds
and three followers. Neither change has been tested here.

### Later, 17 keys

| J | Reason and count | What stayed and why |
|---|---|---|
| 18 | diagnostic 1 | `DarwinTargetInfo` at Targets/OSTargets.h:42. The same dependent `TargetInfo::` use at 132 as in run 4 failed in seven readers. |
| 20 | diagnostic 4 | `DarwinAArch64TargetInfo` (AArch64.h:268), `DarwinARMTargetInfo` (ARM.h:303), `DarwinI386TargetInfo` and `DarwinX86_64TargetInfo` (X86.h:529,918). The failed call at OSTargets.h:46 was reached through target specializations. These are the four recorded unit holds around the error. |
| 22 | diagnostic 1 | `AllocateTarget` at Targets.cpp:112. The same missing helper was still reached through the allocation in Targets.cpp. |
| 24 | file 3 | X86.cpp held `BuiltinInfoX86` (26), `GCCRegNames` (44) and `AddlRegNames` (71). |
| 24 | file 3 | Targets.cpp held `DefineStd` (60), `defineCPUMacros` (76) and `addCygMingDefines` (83). |
| 24 | file 4 | OSTargets.cpp held `getDarwinDefines` (22), `addMinGWDefines` (125), `addVisualCDefines` (138) and `addWindowsDefines` (260). |
| 24 | file 1 | M68k.cpp held `M68kTargetInfo` (M68k.h:26, constructor at M68k.cpp:29). |

All four J24 file rows give “no template named 'OSTargetInfo'”.
The held class used unqualified `OSTargetInfo<Target>` in the return
at OSTargets.h:123 while the template was on the new side. The base
at 42 was qualified. Run 4 J19 actually shows a qualified return here, so this particular
site can be written in at least one image. The four run 3 files
contributed 11 remaining movers
between them. The trace does not say each of the 11 caused a failure.
In particular the helper finally stayed in this file step.

Check by final reason, excluding S7 and inputs, **14 file + 9
diagnostic + 7 reach + 3 finding + 2 physical friend + 1 emitted +
1 ownership merge + 1 unnamed view = 38**.

## 4. What to address if the broad step goes away

These counts partition run 3's **69** non-input stays by the cause
that started each chain, including its followers once. A category
describes the cause or the choice of how much to hold. It does not
assert that a downstream friend tie is dispensable.

| When | Distinct cause | Owned keys | Class and implication |
|---|---|---:|---|
| Before J16 | TargetOptions and isASCII(char) | 2 | (i) Actual destination conflicts. Keep the declarations apart. |
| Before J16 | Changed string in CharInfoTest | 1 | (iii) Comparison correctly noticed different text. Selection of this particular function for a hold was a controller choice. |
| Before J16 | Two digit-call findings | 38 | (iii) Two enclosing units, 29 S7 friends and seven reach holds. Try preserving the original overloads before pinning the callers. |
| Before J16 | IdentifierInfo literal | 2 | (iii) One finding unit and one S7 friend. The changed row merits investigation independently of the digit calls. |
| Before J16 | OpenCL anonymous enum and its users | 3 | (ii) The expansion needs the original enumerator visible across the namespace split. There was no accepted spelling for it. The two functions followed when their type became invisible. |
| Before J16 | Preferred-type arguments | 6 | (ii) Missing usable type-name edits inside the two attribute arguments. (iii) The fallback pinned three file members, then one S7 and two physical friends followed. |
| After J16 | Dependent TargetInfo qualifier | 1 | (ii) Refused dependent member qualifier. Its old-side target was itself an input pin. |
| After J16 | Unqualified getDarwinDefines | 5 | (ii) No claim for the call in the template. (iii) Four derived classes and the allocator were held around it. |
| After J16 | OSTargetInfo in a dependent return | 11 | (ii) Missing qualification at 123. (iii) Whole main files supplied the 11 keys. |

**If only the J16 step changes**, 52 keys already stay in run 3.
All four proposed narrow keys were still moving then, as was
`TargetInfo`. All five received input pins at J16. Holding them
would give 56 direct or existing stays before any new propagation.
The 17 later stays are conditional on the split seen in that run.
Counting them as unavoidable would overstate the evidence. Conversely,
retaining all other movers has not been demonstrated. The edited
macro in run 4 left **47** stays before J16, five fewer. The two
ModuleMap.cpp keys, ModuleMap and the two operators account for the
difference. CustomDiagInfo was still held.

The repeated namespace diagnostics add **zero** observed pins. The
OpenMP paste also adds **zero** observed pins through J19. It is a
separate (ii) missing use-site edit with one identified moving enum,
conditional on the caller staying. Neither the unfinished J20 nor
a result for a new narrow-hold policy is known.
