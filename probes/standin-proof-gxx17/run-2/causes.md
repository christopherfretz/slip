# Judgment 20 input holds in run 2

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e2135e274d44a5d8ba212ae8bca024febcd77622, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge + main; WITHOUT the second round of WP-862.

## A. First parse errors in plan 9

I grouped the first diagnostic for each reader by message, image caret
and source span. All 32 readers fall into three groups. The source
and image lines below match byte for byte, including indentation.
The image is the J20 overlay, not the published patch from plan 10.
Paths start in the clang tree.

| First error | Readers | Image file and line | Source line | Image line |
|---|---:|---|---|---|
| expected a type | 24 | include/clang/Basic/IdentifierTable.h:121 | `  LLVM_PREFERRED_TYPE(tok::TokenKind)` | `  LLVM_PREFERRED_TYPE(tok::TokenKind)` |
| no template named 'OSTargetInfo' | 7 | lib/Basic/Targets/OSTargets.h:123 | `    return OSTargetInfo<Target>::getExnObjectAlignment();` | `    return OSTargetInfo<Target>::getExnObjectAlignment();` |
| no type named 'Severity' in namespace 'clang::diag' | 1 | lib/Basic/DiagnosticIDs.cpp:116 | `  LLVM_PREFERRED_TYPE(diag::Severity)` | `  LLVM_PREFERRED_TYPE(diag::Severity)` |

The first and third carets are in macro arguments. In both trees,
`llvm/include/llvm/Support/Compiler.h:601–605` contains

```cpp
#if __has_attribute(preferred_type)
#define LLVM_PREFERRED_TYPE(T) __attribute__((preferred_type(T)))
#else
#define LLVM_PREFERRED_TYPE(T)
#endif
```

The recorded expansion and type diagnostics show that the front end
took the attribute branch. The second error has no macro expansion.

None of these three errors was recorded at J2 (plan 1). The following
are first appearances in the saved diagnostics, not a claim that an
earlier parse could have reached every site.

* **TokenKind** first failed here at J7 (plan 4, 24 first errors).
  J6 held `clang::IdentifierInfo` for a finding. Its class stayed in
  `clang` at image line 117. **MOVED** — `clang::tok::TokenKind`
  (`4f7533c26124`) became `llvm::tok::TokenKind` in TokenKinds.h:25.
  The argument inside the class still starts with `tok::`.
* **OSTargetInfo** first failed at J18 (plan 9, seven first errors).
  J17 held `clang::targets::DarwinTargetInfo` for a finding.
  **MOVED** — `clang::targets::OSTargetInfo` (`bd1668a5efe6`) is in
  `llvm::targets` at OSTargets.h:21. The stayed Darwin class qualifies
  its base at line 42 but leaves the call at line 123 unqualified.
* **Severity** first gave this exact message at J15 (plan 8, one first
  error). J14 held `clang::diag::CustomDiagInfo` by file, leaving a
  `clang::diag` at DiagnosticIDs.h:65. **MOVED** — `clang::diag::Severity`
  (`1c87a6f1a6f0`) is in `llvm::diag` at DiagnosticIDs.h:85.
  DiagnosticIDs.cpp:22 still imports `clang`. The same macro argument
  had already given “expected a type” as a secondary error at J1 and
  as a first error at J5 (plan 3) through J14. This explains the 25th
  reader with that message at J14. The hold changed the diagnostic
  at an already failing site.

All three keys were proposed movers in plan 9 and enter the input
hold at J20. All three stayed in the published plan.

## B. The two source changes

**Neither change was present.** [Run 1](../run-1/REPORT.md) and run 2
both read the same g++ 13 C++17 stand-in source tree used for the main
reference. They used separate stores. Neither used the December 24
variant with the two edits.

* Compiler.h retained the conditional definition in A. In particular,
  the empty fallback does not mean the macro was emptied in the source.
* clang/lib/Basic/Targets.cpp:97–98 still reads

```cpp
    const char *CCs[] = {"cdecl", "stdcall", "fastcall", "thiscall", "pascal"};
    for (const char *CC : CCs) {
```

I checked the retained source and the round-zero Targets.cpp survey
shard in each store. Both record identical input paths, sizes and
content digests for Compiler.h (21,204 bytes, `dc977356109f8da6`…)
and Targets.cpp (35,374 bytes, `9f0085213f4ebc8b`…).

## C. What the 51 Changed readers contain

**Four of 51** meet the test on every finding that refuted the reader.
**Zero of 51** meet it if “all” includes equal undecided rows in the
raw verify shard. Every shard has some of those. They do not refute
the reader. The four have 912 such rows in addition to seven refutations.

| Reader in clang/lib/Basic | Refuting rows | Unedited definition and source → image lookup key count |
|---|---:|---|
| CodeGenOptions.cpp | 2 | raw_ostream.h:427, 3 → 4 and :789, 5 → 6 |
| LangOptions.cpp | 2 | raw_ostream.h:427, 3 → 4 and :789, 5 → 6 |
| ObjCRuntime.cpp | 2 | raw_ostream.h:427, 3 → 4 and :789, 5 → 6 |
| DiagnosticOptions.cpp | 1 | STLFunctionalExtras.h:65, 0 → 1 |

I replayed all seven observer/key pairs against the J20 overlay with
`slip units --fields --diff`. Each root is a `function_template`
definition, not an instantiation. The two stream operators and the
`function_ref` constructor are in files absent from the edit list.
Every source key survives. The only differences in the field streams
are count increments and inserted keys. Both operators gain
`bd6d951d89`… and the constructor gains `5f41bac990`… in a
`DeclRefExpr`. At line 789 the declarations list also grows from
four to five by the same key. The counts here are specific to these
readers, distinct from the sample reader in the run report.

**The second judge compiled none of the four for J20. There is no
equality verdict for them.** The four had definite verify refusals,
which the comparison excludes. The wrapper log has no assembly
compilation for these four anywhere in the run. Their later `-S -M`
calls are dependency scans only. The cumulative call count stayed at
66 across J19 and J20.

### Other findings

I counted distinct readers per kind across the 51 J20 verify shards
and joined the refuting rows to the judgment by observer and key.
Rows in this table overlap.

| Kind or property | Readers | Rows |
|---|---:|---:|
| changed | 51 | 3,537 |
| changed in an edited file | 23 | 49 |
| removed | 47 | 110 |
| added | 47 | 110 |
| derived_changed | 0 | 0 |
| derived_indeterminate with unequal digests, raw | 9 | 35 |
| of those, refuting | 3 | 8 |
| derived_indeterminate with equal digests, raw | 51 | 52,125 |

The same 47 have both removals and additions. All 47 also have a
`changed` on a member function that is not itself a function template.
Two witnesses cover them — `PointerIntPair::operator==` (PointerIntPair.h:147,
30 readers) and `FixedOrScalableQuantity::print` (TypeSize.h:285,
25 readers), with eight in common. These are members defined in class
templates. Counting those as template context would still leave all
47 with removals and additions. For refutations alone the partition is
four with only Changed, 44 with Changed, Removed and Added, and three
with those three kinds plus DerivedIndeterminate.

## D. Set arithmetic on the 717 J20 holds only

| Change to the input hold | Retained union | Still pinned | Removed from this hold |
|---|---|---:|---:|
| None | F ∪ P ∪ G | 717 | 0 |
| Release all 51 Changed readers | P ∪ G | **688** | 29 |
| Narrow the three parse classes to their named entities | F ∪ T ∪ G | **512** | 205 |
| Both changes | T ∪ G | **56** | 661 |

I joined each reader's recorded inputs to survey member keys and
intersected with plan 9 movers. Each of the 85 reader counts matched
its stored hold and their union matched the 717 held keys exactly.

* F is the union for all Changed readers (509 keys), including the
  mixed readers in C.
* P is the union for the three parse classes (686 keys).
* G is the union for the two string refusals (53 keys). It overlaps
  each of F and P in 51 keys.
* T is the three keys in A. F already contains TokenKind and Severity.
  Only OSTargetInfo adds to F ∪ G. G contains none of T.

No earlier holds, dependent closures, new judgments or predictions of
a published mover count enter these unions.

## E1. Pairing the removals and additions

**110 of 110 pairs are the same source construct under two keys.**
There are 61 static assertions and 49 using directives. None is a
specialization or a function whose parameter type moved. I found no
case of one construct disappearing and an unrelated one appearing.

I paired within a reader by file, line, node and printed name, stripping
only the suffix ` (the part the rule moves)` for directive matching.
Every match is unique and the line text is unchanged in every pair.
This identifies the same occurrence, not equal semantics. All 110
pairs have different unit digests. In particular a directive can import
a different set of names even with identical spelling.

The six most frequent key pairs follow. Counts are distinct readers
per pair. Directive locations give one example each since the same
key recurs across main files. Assertion locations are in LLVM's ADT
directory. Locations apply on both sides.

1. **39 readers** — `using_directive`, clang/lib/Basic/XRayLists.cpp:18
   Removed `<using_directive clang>` — `10eb607288490b3523eb61336d2eacb0c36d045726645809ea855811ef39e716`
   Added `<using_directive clang (the part the rule moves)>` — `c869ae37aaa8f8492fea09cf71f668f08936b8f9e997a865d02a4e1befa0499e`
2. **24 readers** — `static_assert`, llvm/include/llvm/ADT/PointerIntPair.h:172
   Removed `llvm::PointerIntPairInfo::<static_assert>` — `25ae5d25443eb5e99ca284e6da646320e13db208873a9e06c2520cf10ee1f506`
   Added `llvm::PointerIntPairInfo::<static_assert>` — `623e92d7b3a0a434fa21601dce01bea35c297cecf388efac48297fbb8a145e42`
3. **24 readers** — `static_assert`, llvm/include/llvm/ADT/PointerIntPair.h:169
   Removed `llvm::PointerIntPairInfo::<static_assert>` — `58fb894bf7e9295186a6da234e7ad63f54981e33e13e4f7a376e99305eb6192b`
   Added `llvm::PointerIntPairInfo::<static_assert>` — `1c626fd13c6f9afae8a360c80544c06c21ab6b2996d842f45159be9ad3deec7f`
4. **10 readers** — `using_directive`, clang/lib/Basic/Targets/WebAssembly.cpp:21
   Removed `<using_directive clang::targets>` — `7cb2ac0f3698f721a4f2123662196f7bcddded4cd5e4a1997e5ad3559c265ac3`
   Added `<using_directive clang::targets (the part the rule moves)>` — `f5f8a0971d02f6ec9b081c380b881ecbdfd3f341ba331ba99802052c226b9467`
5. **6 readers** — `static_assert`, llvm/include/llvm/ADT/PointerIntPair.h:169
   Removed `llvm::PointerIntPairInfo::<static_assert>` — `5eb277221ad49352863a4d0c64d42eecbbecf1275b372332101b6bf338535967`
   Added `llvm::PointerIntPairInfo::<static_assert>` — `b361e2e0b7f3f1000ec28e0f4f8e48f07dcf59d1295868954376799f36e3411e`
6. **6 readers** — `static_assert`, llvm/include/llvm/ADT/PointerIntPair.h:172
   Removed `llvm::PointerIntPairInfo::<static_assert>` — `61888a7d192fca277da6f7aa5a6768dfdd997e737cee7a8c95d81f72a9116c9b`
   Added `llvm::PointerIntPairInfo::<static_assert>` — `9000671d320ea267b6959ccd1d6e8eed853147130d912bd6a5eee5c982f6ea00`

The remaining pair is the static assertion in
`clang::StringSizerHelper`, AllDiagnostics.h:33 (one reader).
The two assertions in PointerIntPair.h each have two key pairs across
the 30 readers. Matching by line matters because both print the same
name and the order of the keys reverses.

## E2. Members of class templates

**Yes for both samples.** Each canonical root is a `function` (tag
286) defined inside the class template pattern. The first signature
still has dependent PointerIntPair arguments, and the second has a
dependent `this` type with both template parameters. Neither is a
concrete instantiation. Neither header appears in the J20 edit list.

| Member and reader | Key | First differing field |
|---|---|---|
| PointerIntPair.h:147, `llvm::PointerIntPair::operator==`, XRayLists.cpp | `89631faed223ea211eba7d37b036d7875dd7c1dcff05fd7f97e239fb33081a2e` | line 148, `DeclRefExpr` count 2 → 7 at byte 518 |
| TypeSize.h:285, `llvm::details::FixedOrScalableQuantity::print`, WebAssembly.cpp | `2826a28e07e207ea833296156a997535969f82df2aa39583ee5cafad47f38eb7` | line 288, `CXXThisExpr` count 10 → 12 at byte 1149 |

Comparing each full pair of canonical field streams, the image inserts
five and two lookup keys respectively and increments the corresponding
counts. Every source key survives in order. No other field changes.
These are one replay per member, not a result for every reader.

## E3. Changed rows in edited files

Of 49 rows in 23 readers, 44 are two member templates of the same
**stayer**. They lose lookup keys. I grouped by declaration key and
replayed one reader for each distinct source/image digest pair. The
fields below are the first differing canonical bytes. A type can print
differently earlier while retaining the same encoded value.

| Readers | Site and declaration | First differing field | Plan 9 status |
|---:|---|---|---|
| 22 | Diagnostic.h:1347, `clang::DiagnosticBuilder::operator<<(const T &)` | `DeclRefExpr` count at byte 849, 2 → 1 or 3 → 1 | Stayer through DiagnosticBuilder (S7) |
| 22 | Diagnostic.h:1359, `clang::DiagnosticBuilder::operator<<(T &&)` | `DeclRefExpr` count at byte 1225, 2 → 1 or 3 → 1 | Stayer through DiagnosticBuilder (S7) |
| 1 | AllDiagnostics.h:31, `clang::StringSizerHelper` | `declarations` key at byte 205, `a24129c67d95`… → `b922e52afa83`… | Stayer (S6) |

For each overload, 13 readers lose the NullabilityKind insertion
operator (sample XRayLists.cpp). Nine also lose the ObjCRuntime
insertion operator (sample SarifTest.cpp). The DiagnosticLevelMask
operator remains in both groups. These are lookup lists, not evidence
of which overload ran. The third row (Warnings.cpp) replaces the key
of the line 33 assertion in E1. It ties at one reader with four other
rows, one each in Module.cpp and SourceManager.cpp and two in
PartialDiagnostic.h. I broke that tie by filename.

## E4. Earlier holds that preceded the parse failures

* **J6 — IdentifierInfo.** Changed, `IdentifierInfo::isStr` at IdentifierTable.h:230:53, 16 readers, key `27f3bdbf6990`… — first difference in MacroInfo.cpp is the `IntegerLiteral` count 8 → 24 at byte 1714.
* **J14 — CustomDiagInfo.** File hold, one mover in DiagnosticIDs.cpp, first diagnostic “expected a type” at DiagnosticIDs.cpp:116 on `LLVM_PREFERRED_TYPE(diag::Severity)` — no finding or differing field was attributed to CustomDiagInfo.
* **J17 — DarwinTargetInfo.** Changed, `DarwinTargetInfo::getOSDefines` at OSTargets.h:46:5, three readers, key `28471aa7c672`… — first difference in M68k.cpp is the `UnresolvedLookupExpr` count 1 → 0 at byte 380, losing `getDarwinDefines` (`720061a4109f`…).

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e2135e274d44a5d8ba212ae8bca024febcd77622, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge + main, WITHOUT the second round of WP-862.

## F1. Where step 2r stopped

**All eight requested comparisons reached `differing_elems_pass`.** Both
images had a relaxed unit in every case. The relaxed digests, site counts
and ordered kinds matched. Every site was a set. No differing site had
`keep` on either side, and all passed the namespace and payload checks.
The same result holds for **all seven** Changed rows of the four readers
in C, including the second stream operator. This establishes eligibility
for an element-check change alone. The four still lack a compiler verdict.

I replayed one observer at a time with the run's map, declared changes
and overlay from the verify binding. A scratch build traced the two
units at `try_step_2r`, the site checks and the nomination matches,
without publishing anything. The plan declares a closed world. The
migration judge sets `strict_patterns: true`, so `verify_pass` withholds
the closed-world ownership exemption. This matters for losses in edited
headers. With that exemption enabled in a control replay of XRayLists,
both DiagnosticBuilder rows passed, contradicting the stored verdict.
All figures below use the judge's settings.

Site indices start at zero. S denotes a set on **both** sides. The digest
column gives the common prefix after checking all 32 bytes. Gains and
losses compare encoded references by membership. The last column gives
the first refusal inside the element check.

| Judgment and reader | Definition | Relaxed digest | Sites | Index and size before → after | Gained / lost | Refused |
|---|---|---|---|---|---|---|
| J20 CodeGenOptions.cpp | raw_ostream.h:427 | `a42c7585d9cb` | SSS | 0, 3 → 4 | 1 / 0 | gain, class 4 |
| J20 CodeGenOptions.cpp | raw_ostream.h:789 | `14db5fbeff97` | SSS | 1, 5 → 6 and 2, 4 → 5 | 1 / 0 each | gain, class 4 |
| J20 DiagnosticOptions.cpp | STLFunctionalExtras.h:65 | `7a6572a0ddd6` | SSS | 0, 0 → 1 | 1 / 0 | gain, class 4 |
| J20 XRayLists.cpp | PointerIntPair.h:147 | `832decef3bb1` | S | 0, 2 → 7 | 5 / 0 | gain, class 4 |
| J20 WebAssembly.cpp | TypeSize.h:285 | `4601dab8cfdd` | S | 0, 10 → 12 | 2 / 0 | gain, class 4 |
| J20 XRayLists.cpp | Diagnostic.h:1347 | `82d46dcfb0fd` | S | 0, 2 → 1 | 0 / 1 | loss, class 4 |
| J20 SarifTest.cpp | Diagnostic.h:1347 | `82d46dcfb0fd` | S | 0, 3 → 1 | 0 / 2 | loss, class 4 |
| J6 MacroInfo.cpp | IdentifierTable.h:230 | `df3cd77075d1` | SSS | 1, 8 → 24 | 17 / 1 | loss, class 3 |
| J17 M68k.cpp | OSTargets.h:46 | `7b8f34755dc9` | S | 0, 1 → 0 | 0 / 1 | loss, class 3 |

Class 4 is `SCOPED_STAYER`, class 3 is `SCOPED_NON_MOVING`.
At raw_ostream.h:789 the same new key occurs twice. The function_ref
site has one selection row per side. The other differing sites in the
table have zero. In `IdentifierInfo::isStr`, the byte at 1714 starts the
operator lookup set of `memcmp(...) == 0`. The walk writes the set after
the right operand, which explains the `IntegerLiteral` label. The zero
itself stayed zero. Seven keys survive, `0632e2a1c67a`… drops out and
17 class 5 keys enter. The loss fails first.

The following counts cover each entire reader. The two digest walks
agree on all three `digest.relax.sites.*` columns. The remaining columns
are the stored `verify.relaxed.*` counters. Omitted zero counters are
shown as 0. No other relaxation counters were nonzero. The aggregate
`not_admitted` counter carries no reason for an individual join.

| Reader | sets | not_admitted | strings | refused | accepted | patterns | strings accepted | attempts_accepted |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CodeGenOptions.cpp | 151 | 0 | 0 | 2 | 0 | 0 | 0 | 2 |
| LangOptions.cpp | 132 | 0 | 0 | 2 | 0 | 0 | 0 | 0 |
| ObjCRuntime.cpp | 55 | 0 | 0 | 2 | 0 | 0 | 0 | 0 |
| DiagnosticOptions.cpp | 36 | 0 | 0 | 1 | 0 | 0 | 0 | 0 |
| XRayLists.cpp | 1344 | 0 | 0 | 107 | 0 | 0 | 0 | 0 |
| WebAssembly.cpp | 681 | 142 | 0 | 47 | 34 | 34 | 0 | 6 |
| SarifTest.cpp | 1940 | 20 | 2 | 140 | 1 | 0 | 1 | 0 |
| MacroInfo.cpp (J6) | 2340 | 0 | 0 | 196 | 1 | 1 | 0 | 2 |
| M68k.cpp (J17) | 671 | 0 | 0 | 49 | 38 | 38 | 0 | 4 |

## F2. The directive in XRayLists.cpp

**The pair formed and Kiln answered Clear.** At line 18,
`cleared_nominations` returned removed `10eb60728849`… paired with added
`c869ae37aaa8`…. The stored `verify.findings.nominations` and
`nominations_clear` both count 2 findings for that one pair.
`nominations_witnessed`, every `nomination_gap.*` and
`nomination_excluded.moved_parent` are absent (zero).

The outcome tier consumes both sides of a cleared pair. Other findings
still prevent the reader from passing. The verdict retains the raw
findings, and `Definite::listed` includes removals and additions when
populating `ladder_findings`. That is how a cleared pair can appear in
the blame for a rejected reader. Its presence there gives no evidence
of a lookup witness.

## F3. The other four changes in edited files

All four are lookup sets. Both sides have equal relaxed digests and the
same ordered set sites. Each refusal is a class 4 loss in
`differing_elems_pass`. The first differing byte comes from the strict
field replay. The final column covers **all** differing sites.

| Definition | Reader | First differing field | Set changes |
|---|---|---|---|
| Module.cpp:224, `printModuleId` | Module.cpp | byte 848, `DeclRefExpr` count 8 → 1 | sites 0 and 2 of 5 each lose 7 |
| SourceManager.cpp:1217, `likelyhasbetween` | SourceManager.cpp | byte 928, `IntegerLiteral` count 1 → 0 | 9 of 19 sites each lose 1 |
| PartialDiagnostic.h:60, `PartialDiagnostic::operator<<(const T &)` | DiagnosticTest.cpp | byte 718, `DeclRefExpr` count 27 → 1 | site 0 of 1 loses 26 |
| PartialDiagnostic.h:71, `PartialDiagnostic::operator<<(T &&)` | DiagnosticTest.cpp | byte 1094, `DeclRefExpr` count 27 → 1 | site 0 of 2 loses 26 |

None gains an element. In the two main files both sides marked the sites
as main-file sites. That flag alone does not admit a class 4 loss.

## F4. Which of the 47 readers have only these findings?

**17 of 47 have only set changes and cleared directive pairs. The
remaining 30 all have other changes.** Including the four in C gives
21 of 51 candidates on this test. This is a count of readers meeting
the row conditions. It predicts neither equal machine code nor a
number of moves.

I joined the J20 refutations to the verify findings by observer and key.
For each Changed row I required both relaxed units, equal relaxed
digests, matching site counts and kinds, changes confined to sets and
only element checks refusing. I counted the assertion and directive
pairs from E1 separately. A Changed row on a parent declaration counts
on its own even when it repeats a child's changed key. I excluded
undecided rows outside the refutations, as in C.

The 17 readers are ARC, AVR, BPF, CSKY, DirectX, Hexagon, Lanai, Le64,
MSP430, NVPTX, PNaCl, SPIR, Sparc, SystemZ, TCE, VE and XCore (all
`.cpp`). All 17 have `FixedOrScalableQuantity::print` and
`createStringError` (Error.h:1289). All except CSKY also have the two
stream operators in C. Their 66 Changed rows have 82 differing set sites, all gains of
class 4 elements. Each of these sites has zero selection rows on both
sides. The 17 readers have 25 directive pairs and no assertion pairs.

| J20 findings among the 47 | Readers | Rows or pairs |
|---|---:|---:|
| Changed, only the element check refuses | 47 | 3,314 rows |
| Changed, both relaxed units present but unequal relaxed digests | 30 | 167 rows |
| Changed, neither side has a relaxed unit | 30 | 49 rows |
| Static assertion | 30 | 61 pairs |
| Using directive, paired and Clear | 39 | 49 pairs |
| DerivedIndeterminate listed in the refutations | 3 | 8 rows |

Reader counts overlap. The three Changed lines partition all 3,530
Changed rows in the 47 readers. No row failed only on a string,
`keep`, site count or kind. All unequal relaxed digests already differ
in `frame`, before selection rows enter the hash.

* All 30 have a Changed `PointerIntPairInfo` with no relaxed unit.
  In XRayLists the strict declaration list replaces the two assertion
  keys at lines 169 and 172. Warnings.cpp adds the analogous
  `StringSizerHelper` row in E3. The remaining 18 missing-unit rows
  are in PagedVector.h (12), SetVector.h (4) and StringSet.h (2).
* Even folding those parent rows into their assertion pairs leaves
  all 30 with an unequal frame. The 167 rows are in STLExtras.h (110),
  DenseMap.h (28), StringMap.h (22), HashBuilder.h (4), SmallPtrSet.h
  (2) and MapVector.h (1). A dependent range-for can keep a
  strict lookup list. For example, in XRayLists, `is_contained` at
  STLExtras.h:1894 has a `declarations` count 0 → 5 and a
  `DeclRefExpr` count 0 → 5. Only one set site changes, and the frame
  differs. In `PagedVector::clear` at PagedVector.h:152 the
  `declarations` list grows from 17 to 24 and neither side has a
  relaxed unit. In `slip_digest`, `stmt::range_for` writes the statement's
  operator candidates directly with `write_refs_sorted`. That list
  never goes through the expression set join. A zero
  `not_admitted` counter therefore does not imply full coverage.
* FileEntryTest.cpp (2), DiagnosticTest.cpp (2) and FileManagerTest.cpp
  (4) also have derived indeterminate findings on substitutions in the
  GoogleTest printer machinery. The eight are the listed refutations,
  a subset of the 35 unequal derived rows in the raw shards.

Across the 51 J20 readers and the two earlier readers, all 53 individual
replays matched the stored image inputs, translation-unit digest,
finding totals, the kind, key and source/image digests of all 59,960 findings in order,
and the relaxation and nomination counters. No migration or compiler
comparison was run for this reading.

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e2135e274d44a5d8ba212ae8bca024febcd77622, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge + main, WITHOUT the second round of WP-862.

## F5. What survives in the 167 unequal frames

**All 167 rows across ten definitions have the same obstacle.** The
definition-time lookup for a dependent range-for adds candidates for
`operator!=`. Replacing just the statement's candidate list with a
constant marker in a scratch calculation makes **167 of 167 frames and
167 of 167 relaxed digests equal**. Zero retain any other difference
outside sets.

I replayed strict fields once per distinct (key, source digest, image
digest), 37 triples across F5 and F6. I traced the writer offsets in a
separate verification replay of each of the 30 J20 readers, matching
the unit by its strict digest. All 30 reproduced the original finding
kinds, keys and digests in order, input lists, image digest, step 2r
records and relaxation and nomination counters. Counts below include every reader occurrence.

### Two writers, both writing candidate lists

* **R** is the `declarations` count and sorted references written by
  `slip_digest::stmt::range_for` through `Walk::write_refs_sorted`.
  It follows the loop variable. Kiln's `note_dependent_range_for_opers`
  collects ordinary lookup for `!=`, `++` and `*` together on the statement
  in C++17. The `begin` and `end` lookups are separate. The walk reads
  `oper_lookups.set_of_stmt` and never offers R to the expression join.
  Of the 167 lists, 132 gain five and 35 gain seven. All gains in R are
  `operator!=`. The lists sometimes also contain two unchanged
  `operator*` entries. No increment candidate changes.
* **E** is an expression operator list written by
  `slip_digest::templ::expr_map_rows` through
  `Walk::write_refs_sorted_encoded`. It already goes through
  `relax_set_candidate` as `OperLookup`. In strict field output the
  label is `DeclRefExpr` except for the two address-of expressions
  (`UnresolvedLookupExpr`) and MapVector's equality (`CXXThisExpr`).
  The label alone does not identify the writer.

Every changed list is a strict superset. The only changed bytes are
the counts and added encoded references. There is no change of selected
declaration, type, value, using-shadow list or separate spelling fact.
In particular, the two `concat_iterator` functions have five readers
each where an expression change precedes the loop. Grouping by first
difference alone would split each definition in two.

### Counts by definition

Lines identify the function name and the range-for, respectively. Each
tuple gives the sizes of the differing lists in the indicated order.
A leading multiplier counts readers with that tuple. In the first five
rows, **S** means 15 readers with 0 → 5, one with 1 → 6 and six with
6 → 11. When two fields share S they take the same sizes in each reader.

| Definition and loop | Readers | Changed fields in stream order | Source → image |
|---|---:|---|---|
| STLExtras.h:1052, 1058 `concat_iterator::increment` | 22 | optional E `&`, R | R follows S. In five of the six 6 → 11 readers E grows 0 → 1 |
| STLExtras.h:1081, 1087 `concat_iterator::get` | 22 | optional E `&`, R | Same as increment |
| STLExtras.h:1778, 1780 `find_singleton` | 22 | R | S |
| STLExtras.h:1802, 1805 `find_singleton_nested` | 22 | R, E `!=` | S for both |
| STLExtras.h:1892, 1894 `is_contained(initializer_list, …)` | 22 | R, E `==` | S for both |
| DenseMap.h:728, 734 `operator==(DenseMapBase, …)` | 28 | E `!=`, R, E `==`, E `!=` | 5× (2,2,4,2) → (9,9,11,9) · 6× (4,4,6,4) → (11,11,13,11) · 11× (9,9,11,9) → (16,16,18,16) · 6× (13,15,15,13) → (20,22,22,20) |
| StringMap.h:284, 288 `StringMap::operator==` | 22 | E `!=`, R, E `==`, E `==` | All four lists have the same sizes. 15× 1 → 6, 1× 2 → 7, 6× 6 → 11 |
| HashBuilder.h:166, 177 `HashBuilder::add(ArrayRef<T>)` | 4 | R | 3× 17 → 24, 1× 10 → 17 |
| SmallPtrSet.h:453, 458 `operator==(SmallPtrSetImpl, …)` | 2 | E `!=`, R | 1× (12,14) → (19,21) · 1× (19,21) → (26,28) |
| MapVector.h:193, 201 `MapVector::erase(iterator)` | 1 | E `==`, R, E `>` | (18,17,6) → (25,24,11) |

### What the control establishes

In `finalize_pending_unit` I copied the relaxed stream, replaced only
the R count and references at the recorded offsets with one fixed byte,
and recomputed both hashes with the original fact list and selection
bytes. The presence bit stayed in place. The control never changed the
strict output or the verdict. In 60 rows R alone differs. In the other
107 there are also 208 changed E sites, all gains. The control tests
what remains after removing the list. It supplies no selection evidence
for R. In particular, actually dropping the list would leave the first
60 rows with no differing site to explain their strict difference.

## F6. Why 49 rows have no relaxed unit

In both walks of **all 49 rows** the unit's own production recorder was
active and `has_pending_site` was false at `UnitRelax::finish`. That
guard returns `None` before the unit can reach `collect_relaxed`. The
trace distinguishes this from a missing recorder, a nested stream or
a candidate rejected during finalization.

**31 parent rows.** `decl_class::members` writes the non-local class's
other members with `write_key`, sorts and deduplicates their encoded
keys and emits the list. These are member identities. They do not create
lookup sites. Neither parent recorded any candidate edit or fact.
Removing exactly the removed assertion keys from the source list and
their added counterparts from the image leaves byte-identical fields
in every occurrence, including the variant where sorting moves keys.

* PointerIntPair.h:168, `PointerIntPairInfo`, 30 readers. The only
  replacements are the two assertion keys at lines 169 and 172, in
  the 24-reader and six-reader variants of E1.
* AllDiagnostics.h:32, `StringSizerHelper`, Warnings.cpp only. There
  is **one** replacement, the line 33 assertion key.

**18 range-for rows in 15 readers.** R is the only differing strict
field in each. It is the same statement list as F5, with seven more
`operator!=` candidates in every case. These functions have no other
admitted site to produce a relaxed unit. For the measurement only,
I continued to the same masked hash calculation on both sides with
zero admitted sites. All 18 pairs agree in both hashes.

| Definition and loop | Readers | R count before → after |
|---|---:|---|
| PagedVector.h:150, 152 `PagedVector::clear` | 12 | 12× 17 → 24 |
| SetVector.h:357, 359 `SetVector::makeBig` | 4 | 2× 5 → 12, 2× 17 → 24 |
| StringSet.h:32, 33 `StringSet(Container &&)` | 2 | 1× 16 → 23, 1× 23 → 30 |

In `clear` the list at byte 741 belongs to the loop over
`PageToDataPtrs`. The separate qualified `std::destroy_n` lookup has
ADL off and the same two entries on both sides. It is not a set site.
The other two definitions have no expression candidate in the recorder.

## F7. Reader counts under each change

**27 of the 30 meet the row conditions with all three changes.**
That would make 48 of the original 51 with the 21 in F4. This predicts
neither equal machine code nor a number of moves. No compiler comparison
was run here.

Start with F4's test on the J20 refutations, including the directive
pairs already cleared. The three columns add the following allowances.

* **Assertions** treats each pair as one eligible row and lets its parent
  follow only for the corresponding member keys.
* **F5** treats R as a set where a relaxed unit already exists.
* **F6** also considers the separate case where R must supply the first
  site. The table isolates these 18 occurrences even though both cases
  use the same writer.

| Assertions | F5 | F6 | Eligible readers out of 30 |
|---|---|---|---:|
| No | No | No | 0 |
| Yes | No | No | 0 |
| No | Yes | No | 0 |
| No | No | Yes | 0 |
| Yes | Yes | No | 12 |
| Yes | No | Yes | 0 |
| No | Yes | Yes | 0 |
| Yes | Yes | Yes | 27 |

Every reader needs both the assertion and F5 allowances. Of these,
12 need nothing else. Another 15 need F6. The remaining three have
no F6 range-for row and still have eight `DerivedIndeterminate`
refutations for unaccounted substitutions.

| Reader | Remaining rows |
|---|---|
| DiagnosticTest.cpp | 1 deduction at gtest-printers.h:233 and 1 `StreamSwitch` match at raw-ostream.h:66 |
| FileEntryTest.cpp | 1 `FindFirstPrinter` match at gtest-printers.h:325 and 1 `StreamSwitch` match at raw-ostream.h:66 |
| FileManagerTest.cpp | 2 `FindFirstPrinter` matches at gtest-printers.h:325 and 2 `StreamSwitch` matches at raw-ostream.h:66 |

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip e2135e274d44a5d8ba212ae8bca024febcd77622, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
First merge + main, WITHOUT the second round of WP-862.

## F8. Where the range-for selections are

**The front end records range-for choices on the statement.** The expression
join cannot reach them. Of the 185 source/image pairs, only two have
concrete loop choices, for three specializations in all. A scratch
encoding that includes those choices gives identical selection bytes
and equal relaxed digests in **185 of 185** pairs.

### The join

In production, `stmt::range_for` writes R strictly. There is no native
statement result from `gpat::join_set_entries`, whose argument is an
`ExprId`. I added a statement input to that join in a scratch build,
offered R as `OperLookup` and checked the walked list against
`oper_lookups.of_stmt`. The adapter used the same refusal as an
operator with a set but no pattern entry.

**All 13 definitions, on both sides of all 185 pairs, gave
`NotAdmitted` in that probe.** Even the empty lists have a set.
`PatternNode::Oper` needs an expression and a slot. There is no
statement variant, and the dependent head has no condition, increment
or loop-variable initializer expression to join instead. This stops
before `whole_definition_set`, the ADL bit or the comparison of found
declarations. The statement's `OperSetId` by itself carries no such
whole-set mark.

### Which selections exist

I read the live `TokenLessSelection` rows at
`TokenLessCause::Stmt(root)`, following `stmt_pattern_origin` if
present. Every statement here was its own root. Each had five dependent
rows, with no specialization or selected entity and `how = None`.
`stmt_oper_routes_complete` was true throughout. It checks all five
roles on the pattern and on each recorded specialization, plus route
completeness on every row. It does not count instantiations independently.

| Loop | Pairs | Concrete records on each side |
|---|---:|---|
| `PagedVector::clear` | 12 | SourceManager.cpp only, one specialization |
| `SetVector::makeBig` | 4 | Module.cpp only, two specializations |
| `is_contained(initializer_list, …)`, `StringMap::operator==`, `concat_iterator::increment` | 22 each | None |
| The other eight definitions in F5 and F6 | 103 | None |

Each of the three specializations had member `RangeBegin` and
`RangeEnd` with selected declarations. All nine operator choices
(`RangeNe`, `RangeInc`, `RangeDeref`) had `how = Builtin`, no
entity and zero rewrite/reversal flags. No implicit operator had a
`SpecRef`. The reference tables were on, with zero `spec_miss` records
on either side.

I also parsed this C++17 example with recording on.

```cpp
template<class R> void loop(R& r) { for (auto x : r) (void)x; }
void use(int (&a)[2]) { loop(a); }
```

It has **zero live `SpecRef` rows** and zero misses, yet all five
concrete statement rows name the specialization and say `Builtin`.
With a range whose member `begin` and `end` return `int*`, the three
operators stay built-in. Changing the iterator to a class with member
operators gave `Member` and three selected method declarations. Free
operators declared after the template in the iterator's associated
namespace gave `Adl` and three selected function declarations. The
three variants also had zero live `SpecRef` rows and zero misses.

### Selection control

`gpat::encode_sel_rows` takes `WrittenRefId` slots and looks up live
`SpecRefId`s. Merely marking R as a site feeds it **none** of the
statement records. For a separate control I used the same row encoder
on the concrete statement rows, assigning distinct slots to `!=`, `++`,
`*`, `begin` and `end`. Each row writes the specialization reference,
slot, selected entity reference or built-in tag, and rewrite/reversal
bits. I inserted the sorted, deduplicated rows at R's position among
the set sites and recomputed `relaxed` with the F5 marker and unchanged
facts. The dependent placeholders contribute no choices.

There were 183 empty R selections, one with five rows and one with ten.
The full `sel` bytes matched pairwise, including the other sites. I
decoded the new rows and checked every slot, reference and tag against
the front end. All 30 single-reader replays preserved the F5 verdicts
and counters. No migration or compiler comparison was run for this
reading.

### Place under the first rule

I followed `enclosing` and its declaration contexts for each live
written specialization row, deduplicated the specializations and used
`sites::Reader::holder` on both sides. With no row I used the pattern
key as the single `NotCompiled` place.

| Pairs | Compiled here | Compiled by no reader | Class | Another reader | Unknown |
|---|---:|---:|---:|---:|---:|
| F6, R is the only site (18) | 2 | 16 | 0 | 0 | 0 |
| F5, R alone changes (60) | 0 | 60 | 0 | 0 | 0 |
| F5, R and expressions change (107) | 0 | 106 | 1 | 0 | 0 |

The two compiled rows come from **other written references**.
`clear` has three entries at PagedVector.h:155, 158 and 163 for one
specialization. `makeBig` has the member at SetVector.h:360 for each
of two. Their compiled holder unit keys exclude the pattern key, so
`CompiledHere::judge` finds no overlap for the other readers of those
patterns. The class row is MapVector.h:193 in SourceManager.cpp, two
type references in the signature and no concrete loop choice.

### What would need to change

**Front end.** The existing statement records supply the selection
evidence in these cases, including the array example where an
expression join would need a missing `PatternNode::Oper` and `SpecRef`.

**`slip_digest`.** Give R a statement join that checks the root and
complete roles and routes, keeps the strict payload and site position,
encodes concrete choices by role, and includes their specialization
keys in the place search even when there is no written reference.
