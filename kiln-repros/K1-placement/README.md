# K1: placement refuses a wrap with no directive in between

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

## The cut

`$LLVM_SRC/include/llvm/IR/Instruction.h`: the root opening `namespace llvm {`
is at line 29; the wrap position is the declaration `struct AAMDNodes;` at
line 37:1 (byte 1097). Between the opening and the wrap there
are only forward declarations: **no preprocessing directive at all** (checked
on the file: no `#` in bytes 977..1097).

Slip asks for a cut there because `llvm::AAMDNodes` must stay (its members are
defined outside the 398 units) while the other members of that opening move.
The cut is refused in all 64 units that read Instruction.h (all of them lib/IR
units); `obs=64` in the row below. The run records the refusal as class
`stay_not_honoured` at the opening's `llvm` token, with refusal note
`placement:conditional_arm_changes_scope` (Kiln's placement rule 7, the
all-configurations proof). Round counts:

- round 1: `wrap_causes` {"placement:conditional_arm_changes_scope": 6}
- round 2: `wrap_causes` {"placement:conditional_arm_changes_scope": 166, "placement:conditional_entry": 6, "placement:unknown_text": 106}
- round 3: `wrap_causes` {"placement:conditional_arm_changes_scope": 12, "placement:unknown_text": 11}

Rows (round 1, the seven roots refused before any other cause; Instruction.h
first): `round1-root-refusals.tsv`.

Reproduce with any of the 64 units, for example `lib/IR/Instruction.cpp`
(first entry of `compile_commands.json`): ask `placement_admissible` for a
member boundary of the `namespace llvm` opening at Instruction.h:29
at byte 1097 (line 37).

## Why it is refused: every cut depends on every earlier arm

Slip's A6 closure accepts a rule-7 finding only when every one of the 398 units
either has the arm inactive or has a complete check of the cut. Kiln's answer
makes each cut depend on every conditional arm lexed before it in the unit, so
one arm that any unit takes differently refuses every cut that comes after it
everywhere. The run's A6 totals: closed_cuts 2433, refused_cuts
987, incomplete_cuts 2597, waived_arms
116. Only 9 arms are refused, listed in
`refused-arms.tsv` / `refused-arms.json` with the record text Slip stores
(`condition_text`, `kind`, `chain`, `arm`, byte range) and the first unit that
blocks closing it. None of them can change whether a position in Instruction.h
(or Metadata.h, Object/*.h) is a member boundary of `namespace llvm`.

| arm | where | first blocking unit |
|---|---|---|
| resource `inttypes.h` implicit `#else` | `$KILN/resource/include/inttypes.h:101` (chain opened at line 9) | `lib/Remarks/RemarkLinker.cpp` |
| resource `stdarg.h` skipped includes (5) | `$KILN/resource/include/stdarg.h:47,56,61,66,71` | `lib/Support/PrettyStackTrace.cpp` |
| glibc `sys/cdefs.h` `#else` | `/usr/include/aarch64-linux-gnu/sys/cdefs.h:142` (`#ifdef __cplusplus` at 139) | `lib/Support/regcomp.c` (a C unit) |
| generated `Attributes.inc` | `$LLVM_BUILD/include/llvm/IR/Attributes.inc:1` `#ifdef GET_ATTR_NAMES` | `lib/IR/Attributes.cpp` |
| `FileSystem.h` | `$LLVM_SRC/include/llvm/Support/FileSystem.h:48` `#include <sys/stat.h>` (in `#ifdef HAVE_SYS_STAT_H`) | `unittests/Support/CommandLineTest.cpp` |

Each unit's command is in `compile_commands.json` (same order as above, after
Instruction.cpp).

What the store does not hold: the per-unit placement evidence (which cut key
depended on which arm) lives in the run's scratch directory and is not kept,
so the store cannot name the exact cut each arm blocked. Every refused cut
depended on at least one of the arms above; the Instruction.h cut is the
cleanest example because nothing between the opening and the wrap is a
directive. Any cut in a header lexed after one of these arms in the named unit
should show the same dependency.

## What Slip needs (design part: yes)

`placement_admissible` answers from the observed preprocessing of the asking
unit (conditions 1-6: one instance, not in a macro, directive or comment,
member boundary of the named opening), and returns rule-7 findings as hazard
records (chain opener, arm, rule) instead of a refusal, under an explicit
option. Slip then stops gating cuts on arm closure; hazards go to the run's
assumptions and report (residue is acceptable when listed), and are written to
the store. Verify already compares every outcome after apply, so a wrong scope
cannot pass silently. In short: an observed-configuration placement answer
per reader ("this position is a member boundary of opening O in this unit"),
with unobserved arms returned as listed hazards.

pins-explain `site` rows are tab separated: `site`, kind, refusal class,
file, byte lo, byte hi (of the refused token range), the entity the site names
(name or key), `pins=` (keys pinned by the site), `obs=` (units that read the
site), `macro=`, `none=`, `spell=` (spell sub-reason). `pin` rows: `pin`,
entity key, `sites=` (sites that pinned it), `classes=`. Names for keys come
from the run's stay-explain rows. Byte offsets are 0-based into the file as
written; line:col are 1-based.
