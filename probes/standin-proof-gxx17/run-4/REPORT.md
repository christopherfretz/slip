UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 4 uses the empty branch of LLVM_PREFERRED_TYPE in the stand-in.

# Full-destination stand-in, run 4

**Interim reading through judgment 18.** The run is still in progress.
The [judgment counts](judgments.json) refer to verification before
the compiler comparison. The final control trace, result and
independent check are pending.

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

## Why plan 8 lost 486 movers at judgment 16

The controller had 24 judgments left, so the budget shortcut did
not apply. This is the order in `Projection::stay`, reconstructed
from the recorded result and the branches that must be empty to
reach it. There is no separate rejection log for each branch.

1. **Units.** The blame trace has `units_refuted = 0`. A finding at
   an edit is a site target, even when that edit names a mover.
   No emitted refusal supplied a narrow hold through `Narrow::takes`.
   The trace does not record every call's return reason.
2. **Around the first error or finding.** No moving enclosing unit
   survived the search, including the repeat-reader rule for later
   errors. This search uses enclosure. The declarations named by
   the calls and the two enums need not enclose the failing use.
3. **Unnamed view.** No failure had both the `unnamed_view` reason
   and a moving subject. In particular the first errors had subjects
   but their classes were `macro_body` and `spell_rejected`.
4. **Definition recheck.** No unread reader supplied a live, unpinned
   mover. A more specific explanation for an absent key is not known.
5. **Whole files.** No rejected main file contained a mover. The next
   pass took the union over their inputs. I joined the survey file
   memberships to the keys still moving on plan 8 and counted each
   owned key once. A key is exclusive to a group if no other group
   covers it.

### The five readers labelled `finding: Changed`

The label is the first reason in `Rows::cause`. It does not pick a
unique cause. I joined all [922 finding refutations](j16-findings.tsv)
to the verify shard by reader, unit key and kind. None of the 847
`Changed` keys is one of the 814 movers. In fact none is itself
among the 861 owned keys. A digest unit can be a method of a class
that stayed, a file-local function or a template outside the migration.
The table separates the seven changed units with an edited target from
the lookup-set differences. Each of the seven points to an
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
respectively. Their `differing_rows` sections are absent. I assigned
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
`Ladders`' site accumulation. The ladder JSON gives classes and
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

### A narrower count

There are **four distinct owned movers** directly named by the
edited findings and first-error subjects together, against **486**
that stayed. They are `isDigit`, `isHexDigit`, `tok::TokenKind` and
`diag::Severity`. Counting only the finding unit keys would miss
both functions. Adding all the owned subjects of the two test
readers' changed string arguments brings the union to **seven**.
The anonymous diagnostic enum, `SourceRange` and
`SrcMgr::ContentCache` are new. The token enum is already counted.
These are costs in named keys before ties, reach closure or another
judgment. Whether those holds would suffice is **not known**.
