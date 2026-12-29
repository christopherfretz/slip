# Run A — default pass on main

Proposed 857/861, accepted 103/104 (5 by records, 16 by compiler with equal rows, 82 by compiler with differing rows), refused 1, not parsed 0. Exit 1 (`conflicts`), nothing published. 0 conflicts, 239 proof gaps, all roots. Wall 944.47 s, sampled pool peak 11.93 GiB.

Against the [previous pass](../up-front-13/RESULT.md), all 104 [reader decisions](readers.tsv), verify classifications and differing-row counts stayed the same. The [239 roots](findings.tsv) match by ID, class, kind and label.

## The refusal

Only `SourceManagerTest.cpp` remained blocked. The compiler comparison again found `adrp x25` changed to `adrp x24` for the same `TrivialModuleLoader` vtable in `SourceManagerTest_isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody()`. All 239 gaps were in this reader, with 229 Changed, 3 Added, 3 Removed, 3 DerivedIndeterminate and 1 DerivedChanged. None offered a step. The proposed steps file was empty.

## Measurement

Slip `c4b8f2cab04e220914d575e48091bf6c8c53765e` on main, Kiln `b00f5e0dafa784e8a35620e4c373fff995343a5c`, AArch64, g++ 13.3.0 and libstdc++ 13, GNU++23. The [one-pass procedure](https://github.com/christopherfretz/slip/blob/5521bbe0cc88f2d4b8c38f4910fc402c0536d0ae/onboarding/up-front.md#step-1-the-one-pass) moved Clang Basic into the full LLVM destination with closed-world judged control, the same database and 318 owned files, and four declared stays (`clang::TargetOptions`, `clang::isASCII(char)`, `clang::isDigit`, `clang::isHexDigit`). Four job slots, 9 GiB budget, digest off, no back-out, default 40-judgment limit. CPU time was 3648.77 s including children. Pool usage was sampled once per minute as current memory less inactive file pages.

The second judgment of the first plan supplied all 104 verify shards. Three were verified directly and two accepted by outcome. The remaining 99 were open for the compiler. All 104 underwent compiled comparison. The owned tree matched its pre-run snapshot. No published tree was available for a build or tests.
