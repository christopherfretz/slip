# Judgment 35 · where the two names became invisible

RUN 6 TOOL (`proof/run6` `cc7ecfb5d957`, UNLANDED, SEVEN REVIEWED UNITS, MERGE UNREVIEWED), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`.

All five errors below are from verify parsing the image with Kiln.
The compiler comparison did not produce them. The shards say
`diagnosed` and contain no semantic findings. The 58 ladder
refutations are all diagnostics, 9 unedited and 49 unattributed.

## Targets.cpp, ARM.cpp, AArch64.cpp and X86.cpp

The first diagnostic is the same for all four readers at
`clang/lib/Basic/Targets/OSTargets.h:46:5` (4, 1, 1 and 2 errors).

> use of undeclared identifier 'getDarwinDefines'

| Source line 46 | Image line 46 |
|---|---|
| `getDarwinDefines(Builder, Opts, Triple, this->PlatformName,` | `getDarwinDefines(Builder, Opts, Triple, this->PlatformName,` |

The declaration at OSTargets.h:37 and definition at OSTargets.cpp:22
moved to `llvm::targets` in plan 1, J1. The function is an owned
mover (720061a4109f). At J18 it and the calling class moved together.
J22 held `DarwinTargetInfo`. Plan 10, J23 first switched back to
`clang::targets` on line 41 for that class, leaving the declaration
in `llvm::targets`. This is when the unchanged call first failed.

The refutation still has the name and points to the unedited interval
[1702,1703) on the initial g. That site has zero candidates, no slot,
comparison `reader`, and no site refutation. There is no editable
relation to the function at this call. The narrow hold in
`Projection::stay` needs a failed site with a moving subject. The
diagnostic text alone never supplies that relation to the ledger.

## DiagnosticIDs.cpp

First diagnostic at `clang/lib/Basic/DiagnosticIDs.cpp:179:1` (50 errors).

> no member named 'NUM_BUILTIN_INSTALLAPI_DIAGNOSTICS' in namespace 'clang::diag'

| Source line 179 | Image line 179 |
|---|---|
| `VALIDATE_DIAG_SIZE(INSTALLAPI)` | `VALIDATE_DIAG_SIZE(INSTALLAPI)` |

DiagnosticInstallAPI.h:13 changed `namespace clang` to `namespace llvm`
in plan 1, J1. The enumerator on line 22 moves with its anonymous enum
(14372d995), with no separate owned key. J1 and J18 qualified the
macro prefix on DiagnosticIDs.cpp:160 as `::llvm::diag::NUM_BUILTIN_##NAME##_DIAGNOSTICS`.
After J18 held diagnostic inputs, plan 9, J19 restored the source
`diag::NUM_BUILTIN_##NAME##_DIAGNOSTICS` while leaving this enum moved.
The prefix at 6002 went from proposed with one candidate to
`macro_body` with none. The diagnostic names the result of the paste
but has only an Expansion at [6842,6871), no target or site on line 179.
INSTALLAPI already failed at J19. DRIVER came first until J31 held
eleven other diagnostic enums. INSTALLAPI came first at J32.

## Why 165 stayed

The J18 control accepted all five readers after comparison (only three
other tests remained open). The J35 control rejected these five. It
refuted zero units. No direct, nearby, emitted, refuted-name or recheck
hold applied. In `sweep/control/stay.rs`, line 207 calls `whole_files`.
With no moving main-file keys left, lines 450–456 take the inputs.
X86, AArch64, ARM and Targets read 70, 55, 57 and 162 moving keys,
respectively, 162 in union. DiagnosticIDs adds 3 disjoint keys.
Both named entities stayed at plan 15 through this fallback.
