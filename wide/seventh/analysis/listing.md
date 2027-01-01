## The list

items 230, roots 191, conflicts 5, gaps 225, classes `{"spelling": 40, "collision/declaration": 1, "collision/binding": 4, "proof": 183, "unattributed": 2}`

readers `{"total": 1242, "accepted": 1238, "not_parsed": 1, "refused": 1, "no_verdict": 2}`; tool gaps 0

| Items | Roots | Most readers of one item | Label / class / kind |
|---|---|---|---|
| 172 | 172 | 1 | gap / proof / Changed |
| 40 | 1 | 1 | gap / spelling / sema_ambiguous_reference |
| 7 | 7 | 1 | gap / proof / DerivedIndeterminate |
| 4 | 4 | 1 | conflict / collision/binding / denotes_other |
| 4 | 4 | 1 | gap / proof / DerivedChanged |
| 2 | 2 | 1 | gap / unattributed / no_verdict |
| 1 | 1 | 0 | conflict / collision/declaration / ownership_merge |

## The places of the old run

- `ASTMatchers/Dynamic/Registry.cpp:75`: 0 items at the line, 0 in the file; opening not written: no
- `AST/ASTFwd.h:17`: 0 items at the line, 0 in the file; opening not written: no
- `AST/Attr.h:35`: 0 items at the line, 0 in the file; opening not written: no

`place_read_two_ways`: 0 items


Openings not written at the end: 0


## Pins by the plan they came before

| Before plan | New pins | Why |
|---|---|---|

| Map round | Opening | Said | New pins |
|---|---|---|---|

## Readers not accepted

| Readers | The pass says |
|---|---|
| 1180 | mismatch coverage ownership site_blinded |
| 24 | mismatch coverage ownership |
| 18 | coverage ownership |
| 6 | coverage ownership site_blinded |
| 5 | mismatch coverage ownership site_refuted site_blinded |
| 4 | mismatch coverage ownership site_unobserved site_blinded |
| 2 | mismatch coverage ownership spelling site_blinded |
| 2 | coverage ownership spelling |
| 1 | not_parsed coverage ownership spelling site_blinded |

| Distinct readers | Refuted by |
|---|---|
| 333 | finding: Changed |
| 310 | finding: DerivedIndeterminate |
| 286 | finding: Removed |
| 286 | finding: Added |
| 274 | finding: DerivedChanged |
| 1 | binding: - |
| 1 | ownership_merge: merge |
| 1 | diagnostic |

## Images that do not parse

readers with an error 1, with a first error named 1

| Readers | First error | Place (line counted at the image's offset in the source: near, not exact) | One reader |
|---|---|---|---|
| 1 | reference to 'Value' is ambiguous | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp:219` | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp` |

## Stayers by rule

| Rule | This run | Old run |
|---|---|---|
| -:abandoned | 14429 | 13303 |
| S6:pin | 0 | 486 |
| S7:dependent_to_primary | 0 | 377 |
| S7:primary_to_dependent | 0 | 115 |
| PhysicalFriend:physical_friend | 0 | 85 |
| S2:member | 0 | 8 |
| S2:declared_only | 0 | 2 |
| all but `-:abandoned` | 0 | 1073 |
