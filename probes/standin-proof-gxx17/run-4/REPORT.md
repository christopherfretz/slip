UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 4 uses the empty branch of LLVM_PREFERRED_TYPE in the stand-in.

# Run 4, cut during judgment 20 by a host restart, no published result

**Judgment 19 was the last complete judgment.** Emptying
`LLVM_PREFERRED_TYPE` removed the two attribute errors. The broad
hold still happened. At judgment 16 the controller cut the proposal
from **814 to 328** of 861 owned entities. The next plan proposed
327. There is no final moved count, wrong-result count, final reader
classification or independent rebuild. No patch was published.

The [judgment records](judgments.json) and the [486 new pins](j16-pins.tsv)
survived. The per-judgment ladder files record each pin's key, verify
round and reason. The final `judged_control.stays[].files` array was
never written. Below I distinguish recorded pins from the reconstruction
of readers and reasons. I did not restart the migration.

## Plans and causes of staying

| Run | Owned movers proposed in plan order |
|---|---|
| [2](../run-2/REPORT.md) | 861, 857, 819, 817, 816, 815, 814, 775, 774, 57 |
| [3](../run-3/REPORT.md) | 861, 858, 820, 818, 817, 816, 815, 809, 254, 253, 249, 248, 237 |
| 4 through plan 10 | 861, 858, 820, 818, 817, 816, 815, 814, 328, 327 |

| Cause | Run 2 final | Run 3 final | Run 4 at plan 10 |
|---|---:|---:|---:|
| Inputs | 717 | 555 | 485 |
| File | 33 | 14 | 1 |
| S7 | 34 | 31 | 30 |
| Reach | 7 | 7 | 8 |
| Finding | 5 | 3 | 3 |
| Diagnostic | 3 | 9 | 4 |
| Physical friend | 2 | 2 | 0 |
| Emitted | 1 | 1 | 1 |
| Ownership merge | 1 | 1 | 1 |
| Unnamed view | 1 | 1 | 1 |
| **Total** | **804** | **624** | **534** |

I subtracted each plan's stay keys from the same 861 owned keys.
On plan 10 the 504 owned S6 keys match the pins in the J19 ladder
exactly. The other 30 owned stayers follow S7. Plans 9 and 10 also
list 58 keys outside the owned set. The only new J18 pin was
`targets::DarwinTargetInfo` for a diagnostic.

## Why plan 8 lost 486 movers at judgment 16

The controller had 24 judgments left, so the budget shortcut did
not apply. This is the order in `Projection::stay`, reconstructed
from the recorded result and the branches that must be empty to
reach it. There is no separate rejection log for each branch.

1. **Units.** The blame trace has `units_refuted = 0`. A finding at
   an edit is a site target, even when that edit names a mover.
   No emitted refusal supplied a narrow hold through `Narrow::takes`.
   Why each individual call declined is not known.
2. **Around the first error or finding.** No moving enclosing unit
   survived the search, including the repeat-reader rule for later
   errors. This search uses enclosure. The declarations named by
   the calls and the two enums need not enclose the failing use.
3. **Unnamed view.** No failure had both the `unnamed_view` reason
   and a moving subject. In particular the first errors had subjects
   but their classes were `macro_body` and `spell_rejected`.
4. **Definition recheck.** No unread reader supplied a live, unpinned
   mover. Which keys, if any, were unavailable is not known.
5. **Whole files.** No rejected main file contained a mover. The next
   pass took the union over their inputs. I joined the survey file
   memberships to the keys still moving on plan 8 and counted each
   owned key once. A key is exclusive to a group if no other group
   covers it.

### The recorded decision and the reconstructed readers

The J17 ladder records **485** pins with reason `inputs` and **one**
with reason `reach` for J16 (verify round `9223372036854775823`).
They match exactly the owned keys removed between plans 8 and 9.
The reach pin was `clang::getOpenMPSimpleClauseType` (`b448c35249fc`).
Which route triggered it is not known. No J16 pin has reason `file`,
`finding`, `diagnostic` or `emitted`.

The first eight readers below are recorded in the J16 blame rows.
I used the first error or first finding in the order used by
`Rows::cause`. I inferred the last two from their positive verify
shards, accepted string pairs, cached assembly and the emitted
judge's string rule. The cache contains both original and qualified
strings. The exact stored `files` order and any additional readers
whose inputs were wholly covered are **not known**. The reconstructed
union matches every `inputs` key with no extras. The linked pin table
gives the reconstructed contributors per key.

| Leading reason | Readers and owned movers in each input set | Readers | Distinct | Only this group |
|---|---|---:|---:|---:|
| `diagnostic: use of undeclared identifier 'tok'` | `PPMacroExpansion.cpp` 438, `IdentifierTable.cpp` 323 | 2 | 464 | 30 |
| `finding: Changed` | `PPDirectives.cpp` 437, `Diagnostic.cpp` 267, `LiteralSupport.cpp` 432, `DiagnosticTest.cpp` 183, `SourceManagerTest.cpp` 404 | 5 | 440 | 6 |
| `diagnostic: no member named 'Severity' in namespace 'clang::diag'` | `DiagnosticIDs.cpp` 211 | 1 | 211 | 13 |
| `unverified: a string constant changed` (inferred) | `CharInfoTest.cpp` 51, `DarwinSDKInfoTest.cpp` 27 | 2 | 53 | 2 |

The two inferred refusals concern `isDigit('0')` and `VersionTuple(1)`
gaining `::llvm::`. The judge appends “and a changed text is not
accepted yet”. The earlier prediction of 211 covered only the three
run 3 string readers. New errors and changed overloads make that
prediction too small even with both attribute diagnostics gone.

### The five readers labelled `finding: Changed`

The label is the first reason in `Rows::cause`. It does not pick a
unique cause. I joined all [922 finding refutations](j16-findings.tsv)
to the verify shard by reader, unit key and kind. The 847 `Changed` rows
repeat some keys across readers. None of their unit keys is among
the 861 owned entities or the 814 proposed movers. A digest unit can be a method of a class
that stayed, a file-local function or a template outside the migration.

The first finding in **all five** is `3f359f9b1135`,
`DiagnosticBuilder::operator<<(T &&) const` at `Diagnostic.h:1359`.
Its class stayed under S7 with `DiagnosticsEngine`. I replayed the
stored pre/post fields separately for each reader. The first difference
is the `DeclRefExpr` lookup count at byte 1225. All five lose the
moving `operator<<` overloads for `DiagnosticLevelMask` (`92de3720b551`)
and `NullabilityKind` (`dd035b708143`). `PPDirectives.cpp` and
`LiteralSupport.cpp` also lose the one for `const ObjCRuntime &`
(`bd6d951d899e`). The count goes from three to zero in those two
readers and from two to zero in the others. These are possible
lookups. The finding by itself does not show that a selected
overload changed.

The table separates the seven changed units with an edited target from
the lookup-set differences. Each of the seven is a nonmoving caller and points to an
`ImplicitCastExpr` at a call. The other two readers have no edited
finding target.

| Reader | Changed units with an edited target or other evidence | Other Changed rows |
|---|---|---:|
| `PPDirectives.cpp` | `GetLineValue` at 1445 names the mover `isDigit` | 164 sets-only |
| `Diagnostic.cpp` | `ScanFormat` at 595 and `Diagnostic::FormatDiagnostic` at 902 name `isDigit` | 170 sets-only |
| `LiteralSupport.cpp` | `ProcessCharEscape` at 197, `ProcessNumericUCNEscape` at 473, `NumericLiteralParser::ParseDecimalOrOctalCommon` at 1221 and `ParseNumberStartingWithZero` at 1322 name `isHexDigit` | 121 sets-only |
| `DiagnosticTest.cpp` | All Changed targets unattributed. The accepted string pair is in `DiagnosticTest_diagnosticError_Test::TestBody` at 125, for `diag::err_cannot_open_file` in the moving anonymous enum `9a32ff0150ac` | 152 sets-only |
| `SourceManagerTest.cpp` | All Changed targets unattributed. The four test bodies with accepted string pairs are `isBeforeInTranslationUnit` and `getMacroArgExpandedLocation` (enumerators of `tok::TokenKind`), `locationPrintTest` (`SourceRange`) and `getInvalidBOM` (`SrcMgr::ContentCache`) | 233 sets-only |

The first three have one, two and four `verify.relaxed.refused.no_unit`
respectively. For all seven, a stored field replay shows the first
difference is the function pointer type of the implicit cast, from
`bool (*)(unsigned char)` to `bool (*)(char)`. Their `differing_rows` sections are absent. I assigned
those seven counts by matching the edited findings against the separate
spelling evidence. The counters alone do not give a per-key reason.
Across the three readers, ten `spelling` refutations say
`denotes_other`, five each for `clang::isDigit(unsigned char)`
and `clang::isHexDigit(unsigned char)`. All seven targets occur among
those ten places. The proposed qualification reaches a different
key in each case (`7fb3eae474df` and `0da0dafd7aa2`, neither an
owned mover). The last two readers have zero `refused.no_unit`.
Their Changed rows all appear in `differing_rows`. The string pairs
come from `Accepted.texts` and the J16 overlay, separately from the
findings. Each test body stays outside the migration. The additional
qualification of `StringRef` in the last test is outside the owned
mover set.

### The three first errors

All three have claims, all three are **unedited**, and all three
places are in `failures`. In `blame::Round::add`, both edited and
unedited targets insert the site. An unattributed row does not.
The 15 distinct failures comprise ten edited spelling places and
five unedited diagnostic places. The seven edited findings overlap
the spelling places. I reconstructed the subjects by joining map 8
claims on file and exact byte interval across the readers, following
the subject union in `Proposals::observe` and `Proposals::add`. The ladder JSON gives classes and
candidate counts but omits the subject list.

| Reader and first place | Claim and ladder | Only subject |
|---|---|---|
| `PPMacroExpansion.cpp:1611`, `tok` in `TYPE_TRAIT_2`, before `kw_##Spelling` | `refuse`, `macro_body`, `cause use_unrecorded`, zero candidates | `clang::tok::TokenKind` (`4f7533c26124`) |
| `IdentifierTable.cpp:298`, `tok` in `KEYWORD`, before `kw_ ## NAME` | `refuse`, `macro_body`, `cause use_unrecorded`, zero candidates | Same `TokenKind` |
| `DiagnosticIDs.cpp` reading `DiagnosticCommonKinds.inc:6`, `diag::Severity` in `DIAG` | `refuse`, `spell_rejected: admit_image_lookup_failed`, zero candidates | `clang::diag::Severity` (`1c87a6f1a6f0`) |

The two further diagnostic targets are another `tok` at
`IdentifierTable.cpp:336` with the same subject, and `std::size`
at `DiagnosticIDs.cpp:218` with none. The generated
`build/tools/clang/include/clang/Basic/DiagnosticCommonKinds.inc`
is explicitly **owned** despite the read-only build root. Of its
53 readers only `DiagnosticIDs.cpp` makes a claim at this interval.
There is no reach hold for `Severity`. It was moving at J16. The
refused site's pin record and the controller's decision to keep an
entity are separate. The reach trial follows lookup routes to
functions, and this subject is an enum.

### What a narrow hold would cost

**Four owned movers instead of 486** cover every edited finding
target and the three first-error subjects. These are `isDigit`,
`isHexDigit`, `tok::TokenKind` and `diag::Severity`. The ten spelling
refutations add no further key. The two test readers in the finding group have no edited
finding target, so this count does not address their changed strings.

There are two other useful boundaries for the count.

* Taking just the **first finding** of each of the five readers and
  the three diagnostic subjects gives **five** (three possible
  `operator<<` overloads and two enums). Taking these together with
  the edited finding targets gives **seven**. Holding a candidate
  from a lookup list has no demonstrated effect on the changed casts.
* Taking the **four direct targets plus the two test readers' string
  arguments** gives **seven**. The diagnostic ID's anonymous enum,
  `SourceRange` and `SrcMgr::ContentCache` are additional. The token
  enum is shared. Including the three first-finding lookup candidates
  as well gives **ten**.

These are distinct named keys before ties and reach closure. The
minimum sufficient hold is **not known**. No narrower plan was tried.

## Completed judgments

The four verification columns partition 104 readers **before**
compiler comparison. “By outcome” counts mismatches accepted by
outcome. The refutation column counts distinct readers in the
ladder's blame rows and can overlap verification categories.
A negative shard without a refutation does not by itself establish
compiler acceptance. The last completed judgment had 29 diagnostic
readers, 24 reporting “expected namespace name”, four reporting
`getDarwinDefines` undeclared and one reporting `OMPC_SCHEDULE_static`
undeclared.

| Judgment | Plan | Movers | Verified | By outcome | Rejected | Parse failed | Readers with refutations | Sets-only rows |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 861 | 1 | 7 | 4 | 92 | 92 | 227 |
| 2 | 1 | 861 | 5 | 16 | 40 | 43 | 44 | 5134 |
| 3 | 2 | 858 | 1 | 8 | 21 | 74 | 78 | 2468 |
| 4 | 2 | 858 | 5 | 16 | 81 | 2 | 7 | 7369 |
| 5 | 3 | 820 | 1 | 8 | 42 | 53 | 58 | 5607 |
| 6 | 3 | 820 | 5 | 16 | 79 | 4 | 9 | 7220 |
| 7 | 4 | 818 | 1 | 8 | 42 | 53 | 58 | 5608 |
| 8 | 4 | 818 | 5 | 16 | 79 | 4 | 9 | 7221 |
| 9 | 5 | 817 | 1 | 8 | 31 | 64 | 66 | 4221 |
| 10 | 5 | 817 | 5 | 16 | 40 | 43 | 45 | 5271 |
| 11 | 6 | 816 | 1 | 8 | 31 | 64 | 66 | 4221 |
| 12 | 6 | 816 | 5 | 16 | 40 | 43 | 45 | 5271 |
| 13 | 7 | 815 | 1 | 8 | 43 | 52 | 57 | 5706 |
| 14 | 7 | 815 | 5 | 16 | 80 | 3 | 8 | 7319 |
| 15 | 8 | 814 | 1 | 8 | 43 | 52 | 57 | 5706 |
| 16 | 8 | 814 | 5 | 16 | 80 | 3 | 8 | 7319 |
| 17 | 9 | 328 | 2 | 70 | 0 | 32 | 32 | 0 |
| 18 | 9 | 328 | 4 | 91 | 1 | 8 | 8 | 0 |
| 19 | 10 | 327 | 2 | 70 | 3 | 29 | 29 | 3 |

`compiled_here` means there is evidence of compilation in that
reader. Further places may exist. Equal emitted code covers what
these commands compile, with these macros and instantiations.
For example, none of the 156 and 238 differing rows in the two J16
test readers has that classification. This run did not reach a
terminal comparison.

## Interruption and observed cost

The last complete monitor sample was at 4,275.53 seconds. The
compiler wrapper logged 572 assembly invocations. At interruption
53 of 104 J20 verify shards were present. There is no J20 ladder
or final timing record. Total CPU, comparison time and final wall
time are not known.

| Peak seen before interruption | Measurement |
|---|---:|
| Coordinator | 3,171 MiB |
| Largest worker | 1,288 MiB |
| All workers together | 3,049 MiB |
| Largest compiler process | 670 MiB |
| All compiler processes together | 1,477 MiB |
| Shared pool excluding inactive file pages | 13.92 GiB |

The guard recorded neither a stop nor an OOM kill. I checked that
the recorded process was gone, preserved the abandoned scratch
output and removed the stale lock from the store. The completed
records were readable. No Slip or compiler process remained. All job slots were free
and the store was unlocked. There was no patch to apply, link or test.

## Input and prediction

I used the [run 3 command](../run-3/REPORT.md#commands-and-inputs),
release binary, database, ownership list, policy, compiler wrapper,
read-only roots, four workers and memory guard. The store was new.
All 104 commands name g++ 13. The two surveys recorded identical input
paths for every reader and 894 distinct files overall. Only the content
digest of `Compiler.h` changed. It was read by 103 readers. The survey
member keys and their file assignments also matched. Before the survey
I made this one change in the stand-in source. The header remained read-only for Slip.

```diff
--- a/src/llvm/include/llvm/Support/Compiler.h
+++ b/src/llvm/include/llvm/Support/Compiler.h
@@ -601 +601 @@
-#if __has_attribute(preferred_type)
+#if 0
```

A g++ 13 preprocessor check of the header under gnu++17 gave the same
macro table byte for byte before and after. For GCC this macro was
already empty. The change also makes it empty for the front end that
reads these commands. It does not test a compiler using the attribute.

At judgment 16 of run 3 I removed the two groups of attribute
diagnostics from the input join. The remaining three readers together
covered **211** proposed owned movers. `DiagnosticTest.cpp` covered
183, `CharInfoTest.cpp` 51 and `DarwinSDKInfoTest.cpp` 27. Their
exclusive counts were 158, 26 and two, with 25 keys shared by all
three. Holding just that union would leave 598 of plan 8's 809.
This prediction keeps the earlier plan and the remaining readers
fixed. A fresh search can take a different route.

## What the run 3 records showed

All three source names had written references. I read the map claims
and ladder sites and replayed the original commands with the pinned
front end to inspect the reference roles.

* In `OpenMPKinds.cpp`, `IdentifierTable.h:121` has an unqualified
  `Nns` for `tok` and a qualified `Type` for `TokenKind` resolving
  to an enum. `DiagnosticIDs.cpp:116` has the same pair for
  `diag::Severity`. Both come from argument zero of the function-like
  macro `LLVM_PREFERRED_TYPE(T)`, recorded as `Origin::Arg`. The
  planner refused the argument spelling at the original site with
  `spell_rejected: admit_image_lookup_failed`. No candidate reached
  the ladder. This began on plan 4 for `IdentifierInfo`, and on plan 1
  for the anonymous namespace's `StaticDiagInfoRec`, outside the source
  namespace. The counterfactual namespace lookup failed.
* At `OSTargets.h:123`, `OSTargetInfo` is a file-spelled `Nns` resolved
  to a class template, the qualifier of a dependent expression. When
  `DarwinTargetInfo` stayed on plan 10, all seven readers proposed
  `::llvm::targets::OSTargetInfo`. Three still proposed it on plan 11
  and the image had the edit. On plan 12 all seven refused with the
  same image lookup failure, leaving no candidate. Plan 13 restored
  the edit with three proposals.
* The strings came from `GTEST_EXPECT_TRUE` printing `#condition`
  (`isDigit('0')`) and `GTEST_PRED_FORMAT2_` printing `#v2`
  (`VersionTuple(1)`, `SourceLocation()` and later
  `diag::err_cannot_open_file`). Each gained the prefix `::llvm::`.
  The front end follows plain argument hops to
  `Origin::Made` with `MadeKind::Stringize`. I matched the before and
  after digests in `relaxed`'s `Accepted.texts`. At judgment 2
  `verify.relaxed.strings` counted 19, seven and one accepted unit
  pairs in the three readers respectively. At judgment 16 the counts
  were 17, seven and one. In the last reader the first changed string
  had returned to its original spelling and only the diagnostic ID
  differed. The emitted judge's `settle` in
  `crates/slip_cli/src/emitted/judge.rs` refuses `Verdict::Strings`
  at lines 125–130. Accepting only these differences would require
  matching every changed emitted occurrence, by reader and symbol,
  to the exact accepted argument and text pair, accounting for any
  other use of the same bytes.
