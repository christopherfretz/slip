Proposed 857/861, accepted 103/104 (5 records, 16 compiler equal rows, 82 compiler differing rows), refused 1, not parsed 0, exit 1 conflicts (rejected, 2 judgments), conflicts 0, gaps 239, 239 roots / 0 later errors, proof 239 (Added 3, Changed 229, DerivedChanged 1, DerivedIndeterminate 3, Removed 3), 943.90 s wall, 13.55 GiB sampled pool peak.

# Default pass into a full destination

Slip `28dd6805d258dfc262f5c6d55bd57f9cb59f793a` built unchanged with Kiln `b00f5e0dafa784e8a35620e4c373fff995343a5c`. Clang Basic into full LLVM, aarch64, GNU++23, level 22, g++ 13.3.0, libstdc++ 13, closed world, judged control. I followed [the one-pass procedure](https://github.com/christopherfretz/slip/blob/5521bbe0cc88f2d4b8c38f4910fc402c0536d0ae/onboarding/up-front.md#step-1-the-one-pass) with run 7’s `db23-b.json` and four stays. The jobserver supplied four slots in place of explicit `-j`. The budget was 9 GiB. The default 40-judgment ceiling and digest-off setting held. No back-out or cross-check option was set.

## One blocker

The second judgment of plan 1 left only `SourceManagerTest.cpp` refused. No patch was published, so there was no build, link or test of a published tree. Each of its 239 unpublished findings matched one [proof gap](findings.tsv) by kind and entity key. All 239 offered no step, with zero stays, zero waivers and an empty `steps.proposed` (0 bytes).

The compiler comparison returned `Differs` for one symbol beyond text changes, `(anonymous namespace)::SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody()`. The first difference was `adrp x25` becoming `adrp x24` for the same `TrivialModuleLoader` vtable. **No string changed length in that body.** All 52 string constants referenced by its assembly matched, and no assertion argument changed in lines 575–667.

Five other test bodies differed only in printed text. Their 28 argument sites were 21 `ASSERT_EQ` and 7 `EXPECT_EQ`, involving `clang::tok::TokenKind`, `clang::Lexer`, `clang::SourceRange`, `clang::SrcMgr::ContentCache` and the `clang::StringRef` using-declaration. I checked the reader’s two assembly outputs with this revision’s comparator and the stored symbol maps. All 265 overlay files matched the retained image used for run 7.

## Earlier default pass

[Slip `00b31e18e13c0b4beca271778c6ff40dd548a1c9`](../up-front-1/REPORT.md) proposed 857/861 and accepted 101/104 (5 records, 16 compiler equal rows, 80 compiler differing rows), refused 3, not parsed 0. The split comes from the saved `differing_rows` sections. It exited 0 at `budget_exhausted` after two judgments, with a two-judgment limit, no publication and no conflict-list format. Wall 938.54 s, sampled pool peak 10.73 GiB. This pass gained two compiler acceptances with differing rows, `FileEntryTest.cpp` and `FileManagerTest.cpp`.

## Comparison with digest run 7

In [run 7](../up-front-12/RESULT.md), the compiler accepted `SourceManager.cpp` after the digest returned unknown (`DestinationAmbiguous` during move construction), and refused `SourceManagerTest.cpp` after the digest returned equal in core. In the default pass, the compiler accepted `SourceManager.cpp` with differing rows and refused `SourceManagerTest.cpp` for the same register change, leaving [all 104 acceptance decisions](readers.tsv) unchanged.
