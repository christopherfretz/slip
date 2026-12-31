# Lex turn 5 — four refusals about declaration order

All four readers have the same proof gap. **The saved comparison has no
first differing pair of declarations.** It records a difference in the
unit's sequence and equality for every live row. A split namespace in
the shared target headers is a candidate for all four. The two-file
example below reproduces the exact gap by splitting a namespace at a
forward declaration. The store cannot establish that the same event
caused all four.

## What the store says

This is the saved first judgment at Slip `8c7e7c25cff3`, Kiln
`58f15ae50cba`, before the separate Module rename. Only the small
examples below were run. No Clang reader was rerun.

The full refusal text for **each** reader is

```text
the outcome digest is unknown: image: NotCovered(order of declarations changed)
```

The list has one open order-1 item `97aad76a80aa5173`, class `proof`,
kind `digest_unknown`, label `gap`, blocking four refused readers.
The witness is `clang/lib/Basic/Builtins.cpp`. Both `place` and `symbol`
are null, `entities=[]`, `entities_omitted=0`, `tried=[]` and
`resolutions=[]`. The evidence ID is
`d09e4d59e1d6dcf5699d016d7064b12eed881bc0973dcbb488fb5b5a5662c1af`.

Each summary entry has `verify=unverified`, `now=refused`, `first=null`,
`release=null` and zero named movers, held movers and narrow steps.
Each 66-byte verify section 59 has unit verdict `unknown`, the reason
above starting at `image:`, zero row reasons and zero listed rows.
Here are all nonzero counts. Reader paths are relative to `clang/lib/Basic`.

| Reader | Observer prefix | Live equal | Non-live unknown | Non-live added | Non-live removed | First source / image pair |
|---|---|---:|---:|---:|---:|---|
| Attributes.cpp | `0e4238dcded0` | 1,059 | 14,111 | 3 | 0 | absent |
| Builtins.cpp | `5b6b3e5d737e` | 1,031 | 12,982 | 3 | 0 | absent |
| TargetInfo.cpp | `5aa3eee1c026` | 1,248 | 14,232 | 3 | 1 | absent |
| Targets/M68k.cpp | `1cdb5ae5624b` | 1,128 | 14,540 | 3 | 1 | absent |

Kiln's `kiln_sema/src/outcome/sequence.rs` combines the declaration
walk (including block-relative positions and early names), end-of-unit
instantiations and uses of incomplete classes. In `outcome/compare.rs`
lines 151–157, a difference of the sequence digests becomes this one
unknown reason. Slip's `relocate/requalify/outcome.rs` and
`slip_model/src/formats/outcome_digest.rs` retain the verdict, counts,
reasons and selected row differences. Neither the ordered events nor
a mismatch index survive. A first changed row in a different comparison
would not identify the first sequence event.

## What changed in the images

I checked the verify input hashes against the judged overlay and read
the pre-rename source and the image blobs. The paths below are in
`clang`. Lines are the same in source and image.

| Reader | Files with changed bytes | Files with inserted namespace boundaries | Path to the common edits |
|---|---:|---:|---|
| Attributes.cpp | 36 | 9 | `lib/Basic/Attributes.cpp:18` includes `TargetInfo.h` |
| Builtins.cpp | 27 | 5 | `lib/Basic/Builtins.cpp:17` includes `TargetInfo.h` |
| TargetInfo.cpp | 31 | 6 | `lib/Basic/TargetInfo.cpp:13` includes `TargetInfo.h` |
| Targets/M68k.cpp | 37 | 7 | `lib/Basic/Targets/M68k.cpp:13` includes `M68k.h`, which includes `TargetInfo.h` at 17 and `TargetOptions.h` at 18 |

In each case `include/clang/Basic/TargetInfo.h:24` includes
`TargetOptions.h`, which includes `OpenCLOptions.h` at 17. Of 21
changed files common to all four (481 edit spans), three have inserted
namespace boundaries.

* **OpenCLOptions.h:20–215.** One `clang` block becomes an `llvm`
  block interrupted twice. At 22, `class DiagnosticsEngine;` stays in
  `clang`. At 23, `class TargetInfo;` is in the reopened `llvm`.
  The unnamed namespace at 25–66 moves with it, including
  `OpenCLVersionID` (29), `encodeOpenCLVersion` (40) and
  `isOpenCLVersionContainedInMask` (59). The class `OpenCLOptions`
  stays in `clang` at 69–215. Its calls at 123 and 128 now qualify
  the helper with `llvm::`.
* **TargetInfo.h:50–54.** The old `clang` opening becomes `llvm`.
  Line 51 reads `} namespace clang { class DiagnosticsEngine; } namespace llvm {`.
  The forward declarations of `LangOptions`, `CodeGenOptions` and
  `MacroBuilder` follow in `llvm`, then `ParsedTargetAttr` at 57 and
  `TargetInfo` at 217. The forward declaration now ends a separate
  top-level block before these events.
* **DiagnosticIDs.h:24–25,179–381.** The two forward declarations
  `DiagnosticsEngine` and `SourceLocation` and the later class
  `DiagnosticIDs` stay in separate `clang` blocks. Three readers with
  equal outcome digests also read this edit (`IdentifierTable.cpp`,
  `OpenMPKinds.cpp`, `Warnings.cpp`).

There is no textual swap of declarations in these shared edits.
Across the four readers no edit span replaces a newline or semicolon,
and the include directives stay in order. The shared generated
`DiagnosticCommonKinds.inc` edits qualify `diag::Severity` at 165 sites.
The 231 edits in `LangStandards.def` qualify flags. Neither reorders a
list. The include of `OpenCLExtensions.def` at `TargetInfo.h:1745`
remains inside `supportAllOpenCLOpts`.

**How far the common cause can be narrowed.** Among the 28 parsed
images, five verify shards give this sequence reason. The fifth,
`Basic/Module.cpp`, also has separate findings and is outside the
four-reader list item. Exactly five changed headers occur in all five
and in none of the other 23. They are `AddressSpaces.h`, `BitmaskEnum.h`,
`OpenCLOptions.h`, `TargetInfo.h` and `TargetOptions.h`. Only
`OpenCLOptions.h` and `TargetInfo.h` split an opening in that set.
The other three each change one namespace identifier. These two
splits are the first places to inspect for a common cause. The sample
does not separate them.

There is a useful negative control. Section 68 has the same nine
image-only derived keys in `Attributes.cpp`, `Builtins.cpp` and the
**equal** reader `CodeGenOptions.cpp`. They concern
`std::is_reference_v<unsigned int>`, `std::is_base_of_v<llvm::raw_ostream, unsigned int>`
and `std::enable_if<false, unsigned int &&>` (libstdc++ 13
`type_traits:3200:25`, `3365:25`, `106:12`). The other two refused
readers also have these keys and lose two derived keys for
`llvm::is_bitmask_enum` of the anonymous enum containing
`SourceLocation::MacroIDBit` (`llvm/ADT/BitmaskEnum.h:99:8`).
Those losses are absent from the first two. These are one-sided
records, with no sequence positions.

## Two-file reproduction on main

Slip `01eeae51701d42a6947d7a1fc8821b26a07efa6f`, Kiln
`81c9d17ead5e353773b2c8ccfa14ce7b51549afc`. This isolates a possible
mechanism. The template here is synthetic.

`api.h`

```cpp
template<class T> static constexpr int f(T x){return x;}
namespace legacy {
class Sink;
enum Mode { A=f(2) };
}
```

`main.cpp`

```cpp
#include "api.h"
int main(){return 0;}
```

The only step is `stay legacy::Sink`. The one-entry database uses the
kit's GCC 13 command for `Attributes.cpp`, retaining the definitions,
target, optimization, warnings, `-std=gnu++23 -fno-exceptions -fno-rtti`
and other compiler flags. The include paths point only at the fixture,
and the source and output are `main.cpp` and `main.o`. Both files are
owned. With `SLIP_HARNESS=1`, the kit compiler wrapper, a fresh store for each case
and the same judgment options, the command is

```sh
slip migrate run --db db.json --from legacy --to acme \
  --closed-world --placement-assumptions --judged-control \
  --max-rounds 12 --judge-rounds 1 --outcome-digest only \
  --compiler "$CXX=$WRAPPER" --relative-to . --owned main.cpp --owned api.h \
  --unlisted-readonly --steps steps --store store --patch final.patch \
  --vfs vfs.json --declared declared --rounds-dir rounds \
  --summary summary.json --memory 9G
```

Exit 1, one judgment, one proof gap `97aad76a80aa5173`, same full
message as above. The records accept the reader and the digest
refuses it. One live pair is equal. Both non-live pairs are unknown.
The judged header at lines 2–5 is

```cpp
namespace acme {
} namespace legacy { class Sink; } namespace acme {
enum Mode { A=f(2) };
}
```

In this example the relevant pair is the early name for `f<int>`
(template at `api.h:1`, use at 4) and the declaration of `Sink`
(`api.h:3`). Kiln records a name for an internal `constexpr`
instantiation at the start position of its enclosing top-level block
(`sequence.rs`, `taken_names` and `takes_a_name`). In the source that
position precedes `Sink`. In the image the enum's block starts after
`Sink`. The printed order of lines 3 and 4 is unchanged.

Each of these independent controls exits 0 with an equal digest on
main — remove the stay, put the forward declaration after the enum,
remove `static`, or replace `f(2)` with `2`. Wrapping the enum in an
unnamed namespace still reproduces the refusal. The turn 5 binary
also refuses the two-file example and accepts both the non-static and
forward-declaration-last controls. The example establishes that this
diagnostic can result from a block boundary alone. Naming a specific
early instantiation in the four real readers would require evidence
absent from the saved judgment.
