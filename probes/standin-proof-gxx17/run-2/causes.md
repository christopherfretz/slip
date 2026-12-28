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
