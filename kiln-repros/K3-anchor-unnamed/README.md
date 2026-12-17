# K3: qualified call of an overload set in dependent code has no anchor

- Kiln revision of the run: `833461032d3a18f3000214a1c021e1194c3f64ae` (Kiln 1.4.0+833461032).
- LLVM 19.1.7 (llvmorg-19.1.7), configured with CMake for Linux aarch64,
  `clang++-19`, `-std=c++17`, glibc 2.41 headers (`/usr/include`), Kiln's own
  resource headers (`$KILN/resource/include`).
- Paths: `$LLVM_SRC/` = the `llvm/` directory of the LLVM source tree,
  `$LLVM_SRC/../` = the monorepo root (googletest is under
  `$LLVM_SRC/../third-party`), `$LLVM_BUILD/` = its CMake build tree (generated `.inc` headers live in
  `$LLVM_BUILD/include/llvm/...`), `$KILN/` = a Kiln checkout at the revision
  above. `/usr/include` is the system's.
- Run: Slip `migrate` renaming the root namespace `llvm` -> `mason` over 398
  units (SupportTests + lib/IR closure), closed world, 6 rounds.

## The sites

| site | written | enclosing | unit (command in `compile_commands.json`) |
|---|---|---|---|
| `$LLVM_SRC/include/llvm/Support/CFGUpdate.h:107` | `llvm::sort(Result, [&](...) {...})` | `template <typename NodePtr> void LegalizeUpdates(...)` | `lib/IR/Dominators.cpp` (obs=4) |
| `$LLVM_SRC/include/llvm/ADT/bit.h:347` | `llvm::bit_width<T>(Value - 1u)` | `template <typename T> T bit_ceil(T Value)` | `lib/Support/APInt.cpp` (any of obs=351) |
| `$LLVM_SRC/include/llvm/ADT/GenericCycleInfo.h:184` | `llvm::make_range(block_begin(), block_end())` | member of class template `GenericCycle<ContextT>` | `lib/IR/CycleInfo.cpp` (obs=3) |

`sites.tsv` has the three rows verbatim with line:col and the source line;
`sites-all.tsv` has all 110 `anchor_unnamed` rows of the run (also
`llvm::is_contained`, `llvm::append_range`, `llvm::erase`, `llvm::to_underlying`,
`llvm::countl_zero`, `detail::isPresent`, ...: the same shape).
`pins.tsv`: the pin rows of `llvm::sort`, `llvm::bit_width`, `llvm::make_range`.

Class: `spell_rejected`, sub-reason `anchor_unnamed`. Each is a qualified call
`llvm::f(...)` whose arguments are type-dependent, so overload resolution
waits for instantiation. Slip renames `llvm::` to `mason::` (or keeps it) at
such a site only if it knows which namespace the qualifier names and that every
candidate the name can find is on one side of the move. Kiln's written-ref
record for the anchor `f` has neither `found` nor `entity` here, and Kiln gives
no candidate set at definition time, so Slip cannot decide and pins the
candidates (`pins=` in the rows).

## What Slip needs

For an unresolved qualified id (dependent call, overload set): the namespace
the qualifier names, and the candidate set that qualified lookup of the name
finds in it at definition time (the declarations visible at that point).
Slip then reroots `llvm::` when all candidates are on one side.

pins-explain `site` rows are tab separated: `site`, kind, refusal class,
file, byte lo, byte hi (of the refused token range), the entity the site names
(name or key), `pins=` (keys pinned by the site), `obs=` (units that read the
site), `macro=`, `none=`, `spell=` (spell sub-reason). `pin` rows: `pin`,
entity key, `sites=` (sites that pinned it), `classes=`. Names for keys come
from the run's stay-explain rows. Byte offsets are 0-based into the file as
written; line:col are 1-based.
