# WP-449 placement regression

The judged slice changed from 1,417 to 178 movers out of 2,837 when
Slip changed its Kiln pin from `bc441d23d` to `4ec98fc9e`. The tested Slip
heads are `06166fafa` and `e68673653` respectively. Both runs converged.
The newer pin records no wrong outcome and two new Verify rejections.

The EDTS reports describe individual reader refusals. The adopted pin ledger
records which keys actually became pins. Joining them by file and byte range
shows that 117 `stay_not_honoured` roots contribute 1,257 of the 1,274 newly
adopted round-two keys, with 1,200 exclusive to that refusal class. Round three
adds 205 keys, all at one or more of its 19 wrap refusals. These counts include
one key once per class and the classes can overlap.

| Round two placement verdict | Roots | Reader reports | Adopted keys | Example opening offsets (bytes) |
| --- | ---: | ---: | ---: | --- |
| `ConditionalArmChangesScope` | 98 | 1,260 | 1,125 | CommandLine.h 1503, AMDGPUMetadata.h 723, MathExtras.h 774 |
| `ConditionalEntry` | 44 | 820 | 396 | ADL.h 480, ilist_node_options.h 510, VirtualFileSystem.h 1210 |
| `UnknownText` | 16 | 386 | 220 | Casting.h 800, Endian.h 799, APInt.h 843 |

The package's pins include each refused root's mover set. The S6 seed
population rises from 595 to 1,845 at the next fold.

## Minimal placement queries

`minimal.rs` uses the same C++17 fixtures and byte cuts at both pins.
Compile it against the Slip checkout's native `slip_kiln` library. Also
link `kiln_driver` and pass `--cfg wp194_scoped` at the newer pin to
execute the additional scoped query. Each test asks for the start of
`int stay();` within the written `legacy` opening.

| Fixture | Byte | `bc441d23d` TU-wide | `4ec98fc9e` TU-wide | `4ec98fc9e` scoped |
| --- | ---: | --- | --- | --- |
| Inactive optional include before a preceding sibling | a.cpp 92 | OK | ConditionalArmChangesScope | OK |
| Inactive optional include in the opening's preceding gap | a.cpp 71 | OK | ConditionalArmChangesScope | ConditionalArmChangesScope |
| Earlier inactive include of the live header in another scope | root.h 44 | OK | ConditionalEntry | OK |
| Command-line macro in the opening's preceding gap | a.cpp 35 | OK | UnknownText | UnknownText |
| Command-line macro opening a namespace before a preceding sibling | a.cpp 60 | OK | UnknownText | OK |

WP-5271 tracks proving inactive include targets inert in the first two
fixtures. The alternative-entry case illustrates the TU-wide scope
obligation. The command-line macro cases illustrate why the same public
`UnknownText` verdict can have different results under the scoped query.

## Retained corpus replay

`replay.rs` executes Map against a scratch copy of the retained store, with
its original observer, transform and round basis. It verifies pre-image input
content and records the TU-wide and scoped placement answers on the planned
cuts. Use the resource directory from the original run.

For producer diagnostics, apply `kiln-witness.patch` in the pinned Kiln
checkout and rebuild. Export `KILN_PROBE_PLACEMENT_UNKNOWN=1` for the
replay. The patch prints the source coordinates and include chain of
unwitnessed R1–R3 hazards and H3/H4 refusals in Kiln. It retains the
existing public verdicts and has no effect with the flag unset.

## Guard-skipped Compiler.h witness

`corpus-placement.rs` deserializes the CommandLine.cpp observer from the
retained slice plan, relocates the source and build roots to a local copy
of the corpus and asks about member boundaries of the three observed
openings. This is a local producer replay using the saved compile command.
The separate retained-store replay uses the original input tree.

All three cases refuse at H4's guard-skipped child lookup in
`config_scope.rs` (the `file_ends_at_boundary` aggregate for Compiler.h).
The token is the include directive's `#`. Both queries return
`UnknownText` at the listed cuts.

| Opening and cut (bytes) | Refused include (bytes) | Include path to this opening |
| --- | --- | --- |
| Casting.h 800, cut 816 | Casting.h 646 `#include "llvm/Support/Compiler.h"` | CommandLine.cpp → MemoryBuffer.h → CBindingWrapping.h → Casting.h |
| Endian.h 799, cut 815 | Endian.h 624 `#include "llvm/Support/Compiler.h"` | CommandLine.cpp → FileSystem.h → MD5.h → Endian.h |
| APInt.h 843, cut 859 | APInt.h 639 `#include "llvm/Support/Compiler.h"` | CommandLine.cpp → StringExtras.h → APSInt.h → APInt.h |

`skipped-child.rs` reduces this H4 case to four files. The main file
includes a guarded `compiler.h` before including `root.h`. The second
include of `compiler.h` is skipped in `root.h` at byte 13. The first
entry of `compiler.h` has a conditional include of `optional.h`, whose
only text is `int optional();`. Query `root.h` byte 66.

| End of compiler.h before its guard closes | Extra flag | `bc441d23d` TU-wide | `4ec98fc9e` TU-wide | `4ec98fc9e` scoped |
| --- | --- | --- | --- | --- |
| Optional include in inactive arm | none | OK | UnknownText (H4) | UnknownText (H4) |
| Optional include in active arm | `-DALT` | OK | OK | OK |
| Optional include followed by `int boundary();` | none | OK | ConditionalEntry | OK |
| Optional include replaced by a conditional `#define` | none | OK | OK | OK |

This reduced case shows that an inactive include can clear the boundary
state of an earlier child entry and cause H4 to refuse a later guard-skipped
include of that child.

In the corpus the first entered Compiler.h comes through CommandLine.h,
ArrayRef.h, Hashing.h and ErrorHandling.h. The first boundary loss is
the inactive `#include <sal.h>` at byte 806 under `_MSC_VER`; the
closing directive at 823 retains the cleared state. Two further
inactive include operands are `<sanitizer/msan_interface.h>` at byte
14922 and `<sanitizer/asan_interface.h>` at byte 15482. The preserved
boundary remains false at EOF.

`corpus-placement-overlay.rs` repeats the queries with only these
directives blanked, preserving byte offsets. Removing each sanitizer
include alone or both together leaves the H4 refusal. Removing all
three changes the entered Compiler.h boundary from false to true,
and all three listed cuts become scoped OK and TU-wide
`ConditionalEntry`. This is a diagnostic overlay restricted to one
known observer and configuration. It does not establish that those
include targets are neutral when entered in another configuration.
