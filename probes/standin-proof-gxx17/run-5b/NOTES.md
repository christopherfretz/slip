UNLANDED PROOF BRANCH, PARTS UNREVIEWED, HOLDS BY HAND POLICY (a decision figure: the tool did not find these holds itself).
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.
Run 5b uses the same empty branch of LLVM_PREFERRED_TYPE as run 4.

# Run 5b, two-judgment trial

**All 15 owned tok keys and all 21 owned diag keys stayed, yet
lookup still found empty namespaces in the destination.** The full
run was stopped during its initial survey after the trial answered
this question. It published no result. The number below is a proposal.

Plan 1 proposed **755 of 861**. The 106 stays were 62 policy keys,
28 S7 friends (18 primary to dependent, ten in reverse) and 16 reach
followers. All 77 initial stays from [run 5a](../run-5a/REPORT.md)
retained their rules. The [policy](holds.policy) added 29 distinct
keys with no additional followers. Four were TargetOptions and the
three OpenCL keys. Five were the remaining tok keys. Eighteen were
the diag movers in run 5a plan 6. I also held CustomDiagInfo, which
had already stayed at J10 in run 5a, to cover the entire inner
namespace. The final addition was SanitizerKind. The anonymous
namespace trio and 15 anonymous enums use full keys.

The trial used a fresh store and reached its two-judgment budget in
749.28 seconds, exit zero. At J2, 21 readers passed by records and
79 by compiled comparison. Four were refused.

| Reader | First error or finding in J2 |
|---|---|
| IdentifierTable.cpp | TokenKinds.def:300, `no member named 'kw_auto' in namespace 'llvm::tok'`. The macro at 298 uses `tok::kw_ ## NAME` inside the moved IdentifierTable function. |
| DependencyDirectivesScanner.cpp | Line 127, `reference to 'tok' is ambiguous` at `tok::TokenKind`. |
| DiagnosticTest.cpp | Line 41, `reference to 'diag' is ambiguous` at `diag::err_target_unknown_triple`. |
| DiagnosticIDs.cpp | Changed declarations for `StringSizerHelper`, AllDiagnostics.h:31:38. The compiler recorded no emission written with a moved name. |

## How the empty blocks survive

The map replaces the outer `clang` with `llvm` (for example at
DependencyDirectivesScanner.h:23 and DiagnosticIDs.h:23). It leaves
the inner namespace opening in place. Around a retained declaration
the image closes both namespaces, opens the original pair, then
reopens the destination pair after the declaration. The inner
namespace exists even when neither destination block has members.

| Image file | Empty destination openings |
|---|---|
| Diagnostic.h | `llvm::tok` at 56 and 58 around the TokenKind forward declaration |
| DependencyDirectivesScanner.h | `llvm::tok` at 25 and 26 around the same forward declaration |
| DiagnosticIDs.h | `llvm::diag` at 28 and 101 around the retained diagnostic declarations |

For example, the source at DependencyDirectivesScanner.h:26 is
`enum TokenKind : unsigned short;`. The image there reads
`}} namespace clang { namespace tok { enum TokenKind : unsigned short; }} namespace llvm { namespace tok {`.
The first component of a qualified name can therefore select an
empty namespace or be ambiguous even after the whole family stays.
