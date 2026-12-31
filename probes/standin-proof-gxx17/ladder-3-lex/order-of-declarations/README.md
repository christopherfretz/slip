# Declaration order in Lex turns 5 and 6

**Five distinct readers, zero matching calls found in the saved sources.** The number after the first differing `Name` event is **unknown**. Neither turn recorded that event. Both stores were removed in the disk cleanup, and neither was rebuilt. This check used the retained reports, edit indexes, input snapshots and dependency files. No compiler or migration was run.

Turn 6 lists five readers for `97aad76a80aa5173`. Turn 5 lists four of those five. Each of the nine summary entries says `now=refused` and `first=null`. The item in both lists has no place, symbol or entities. Its complete reason is `the outcome digest is unknown: image: NotCovered(order of declarations changed)`.

## Reader checks

Paths below are under `clang/lib/Basic/`. The header counts give candidate split files from the saved dependencies and insertion spans, in turn 5 / turn 6 order. They are independent of the missing event positions.

| Reader | Turns refused for this reason | Headers | Ordinary function passing a lambda to a constexpr template | First differing event |
| --- | --- | --- | --- | --- |
| Attributes.cpp | 5, 6 | 9 / 9 | None found. The call to `llvm::any_of` at `ParsedAttrInfo.h:101` is inside the in-class definition of `ParsedAttrInfo::hasSpelling`, implicitly inline. | Unrecorded |
| Builtins.cpp | 5, 6 | 5 / 6 | None found. The reader itself has no lambda. | Unrecorded |
| TargetInfo.cpp | 5, 6 | 6 / 8 | None found. The brackets at line 836 index `Name`. | Unrecorded |
| Targets/M68k.cpp | 5, 6 | 7 / 8 | None found. No lambda in the `clang::targets` block at lines 26–257. | Unrecorded |
| Module.cpp | 6 | — / 5 | None found. The three local lambdas are used directly or stored in `std::function`. | Unrecorded |

In `Module.cpp`, `CmpPlatformEnv` (76) is called at 93, `needUpdate` (332) at 336, 345 and 351, and `VisitModule` (696) through `std::function` at 713 and 725. The two lambdas in `Module.h:859–860` are default arguments of `setVisible`. The turn 5 verification shard for Module also had a sequence reason, but [its separate findings put it outside the four-reader list item](../turn-5/order.md).

## What survives of the split

The saved overlay indexes have identical before and after content IDs and edit spans in both turns for `Basic/OpenCLOptions.h`, `Basic/TargetInfo.h` and `Basic/DiagnosticIDs.h`. All five readers depend on the first two. The [turn 5 image inspection](../turn-5/order.md) shows a boundary around the **forward declaration** of `DiagnosticsEngine` at `OpenCLOptions.h:22` and `TargetInfo.h:51`. The other pair at `OpenCLOptions.h:69–215` surrounds the class definition. Neither header contains a qualifying lambda. These textual boundaries do not identify a differing event.

For the source check, the saved GCC dependencies selected 101 distinct owned inputs in turn 5 and 105 in turn 6. Their bytes were checked against each turn's pre-run SHA-256 manifest. I checked the reader files and candidate lambdas in those inputs, including headers with zero-width source edits. GCC dependency lists can differ from Kiln's active inputs. They cannot establish the order of events in a preprocessed unit.

Kiln `58f15ae50cba` and `a98f67119ddb` compare sequence digests in `kiln_sema/src/outcome/compare.rs:151–157`. A difference gives the unit-level reason above. Slip's section 59 stores the verdict, reason, counts and selected row differences, with no event list or index. Even the kind of the first difference is unavailable. Naming a declaration, or claiming that a call followed it, would require evidence these runs did not save.
