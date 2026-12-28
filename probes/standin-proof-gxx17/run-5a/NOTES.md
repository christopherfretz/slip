UNLANDED PROOF BRANCH, PARTS UNREVIEWED, HOLDS BY HAND POLICY (a decision figure: the tool did not find these holds itself).
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 5a uses the same empty branch of LLVM_PREFERRED_TYPE as run 4.

# Run 5a, first broad hold at judgment 12

**The proposal fell from 768 to 437 of 861 owned entities.** These
are proposals while the run is in progress. No published count or
independent rebuild is claimed at this checkpoint.

| Plan | Judgments through J12 | Proposed movers | Newly held | What led to this plan |
|---:|---|---:|---:|---|
| 1 | 1–2 | 784 | 77 | 33 policy keys, 28 S7 friends, 16 reach followers |
| 2 | 3–4 | 783 | 1 | J2 TargetOptions redefinition |
| 3 | 5–6 | 782 | 1 | J4 OpenCLVersionID, missing OCL_C_11P |
| 4 | 7–8 | 781 | 1 | J6 encodeOpenCLVersion |
| 5 | 9–10 | 780 | 1 | J8 isOpenCLVersionContainedInMask |
| 6 | 11–12 | 768 | 12 | J10 main files, 10 Sanitizers.cpp keys and one DiagnosticIDs.cpp key, plus one reach follower |
| 7 | After J12 | 437 | 331 | The same five diagnostics survived. Their inputs contain 327 movers. Four more followed. |

## Five first diagnostics at J12

Locations below use the judged image. For the two expansion-only
records, the location is the invocation reported in the trace.

| Reader | Place | Message | Proposed keys in inputs | Exclusive to reader |
|---|---|---|---:|---:|
| Sanitizers.cpp | Sanitizers.cpp:23, expansion Sanitizers.def:41 | `use of undeclared identifier 'SanitizerKind'` | 28 | 0 |
| IdentifierTable.cpp | TokenKinds.def:300 | `no member named 'kw_auto' in namespace 'llvm::tok'` | 278 | 54 |
| DiagnosticIDs.cpp | DiagnosticIDs.cpp:168 | `no member named 'NUM_BUILTIN_DRIVER_DIAGNOSTICS' in namespace 'clang::diag'` | 205 | 30 |
| DependencyDirectivesScanner.cpp | DependencyDirectivesScanner.cpp:127 | `reference to 'tok' is ambiguous` | 240 | 16 |
| DiagnosticTest.cpp | DiagnosticTest.cpp:41 | `reference to 'diag' is ambiguous` | 178 | 3 |

I intersected the owned movers of plan 6 with survey membership
across each reader's inputs. The five sets overlap, with 23 keys
common to all five. Their union contains 327 keys, all newly held.
The four outside the union are S7 `CodeGenOptionsBase` via
`CompilerInvocationBase` and three S6 pins taking `LangOptions` —
`tokenIsLikeStringLiteral`, `getOpenMPSimpleClauseType` and
`isFunctionLocalStringLiteralMacro`. Plan 7 added 330 S6 and one S7.
