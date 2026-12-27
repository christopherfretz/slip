# WP-850: figures

Final: the run ended by itself. Every figure here: x86_64, clang++ 19.1.7, C++17, clang level 19 from the database, libstdc++ 14.2.0-19, closed world, engine (`--judged-control`), destination full, 104 units, 318 owned files. Tool: Slip `86c209a1ad37230085c215716a38075d1701004f`, front end `3c6aabacdcc87e245ea64f7d5f2499670f90f05a`, `SLIP_TRIAL_REACH_HOLDS=1`, `SLIP_TRIAL_ROWS` and `SLIP_TRIAL_ENGINE` unset. One hand change of the sources: `header.diff`. The reference is the run of main `4a14071977ad` (`probes/standin-pin/a-short` on branch `probes/standin-pin`); it was stopped after judgment 8.

**In short.** It publishes, and what it publishes is small: 55 of 861 owned movers (6.4 %). It is not a cure of what stops the reference. Up to plan 5 the run is the reference with a few more holds: 18, 18, 18, 20, 20 of 104. After judgment 10 the tool finds no entity to name from the errors and nothing left in the refused files themselves, so it holds everything that the 84 files left over read, 711 entities at once. The 104 of 104 at the end is the acceptance of a plan that moves almost nothing.

## Judgments

Accepted = `verified` + accepted by outcome. A plan has two judgments; the second one counts.

| judgment | plan | accepted of 104 (verified + by outcome) | rejected | not parsed | reference: accepted / rejected / not parsed |
|---|---|---|---|---|---|
| 1 | 1 | 8 (1 + 7) | 4 | 92 | 8 / 4 / 92 |
| **2** | 1 | **18** (5 + 13) | 42 | 44 | **18** / 42 / 44 |
| 3 | 2 | 9 (1 + 8) | 22 | 73 | 9 / 22 / 73 |
| **4** | 2 | **18** (5 + 13) | 82 | 4 | **18** / 82 / 4 |
| 5 | 3 | 9 (1 + 8) | 5 | 90 | 9 / 8 / 87 |
| **6** | 3 | **18** (5 + 13) | 13 | 73 | **18** / 17 / 69 |
| 7 | 4 | 11 (1 + 10) | 9 | 84 | 11 / 12 / 81 |
| **8** | 4 | **20** (5 + 15) | 10 | 74 | **20** / 14 / 70 |
| 9 | 5 | 11 (1 + 10) | 9 | 84 | not reached |
| **10** | 5 | **20** (5 + 15) | 10 | 74 | not reached |
| 11 | 6 | 101 (3 + 98) | 0 | 3 | not reached |
| **12** | 6 | **103** (5 + 98) | 0 | 1 | not reached |
| 13 | 7 | 102 (3 + 99) | 0 | 2 | not reached |
| **14** | 7 | **104** (5 + 99) | 0 | 0 | not reached |

No judgment has an `unverified` reader. At plans 3 and 4 this tool accepts the same number as the reference; four more readers do not parse and four fewer are rejected.

| plan | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|---|---|
| stays, this run | 0 | 3 | 40 | 96 | 97 | 866 | 870 |
| stays, reference | 0 | 3 | 34 | 89 | | | |

Stays are the lines of the store's `stay-explain` file, without its `adl_reach_lost` lines, which hold nothing. The six more at plan 3 are the six reach holds.

## Published

| | this run |
|---|---|
| published | **yes**; stop reason `refusal_free`, plan `complete`, judged control `published`, exit code 0 |
| moved of owned movers | **55 of 861 (6.4 %)**; 806 stay |
| changed files | 16 |
| `BasicTests` on the published patch: listed / passed / failed / skipped | 84 / 81 / 0 / 3 |
| the same before the migration, with `header.diff` | 84 / 81 / 0 / 3 |
| plans / judgments | 7 / 14 |
| entities held / ties | 771 / 33, and 2 for a friend first declared there |
| wall time | 55:12 |
| CPU seconds | 24,285 (user 23,635 + system 650) |
| largest process | 1,313,740 KB |
| workers | 8 job slots, no `-j` |

- The proof: a real copy of the tree with `run/final.patch` applied, all 104 units compiled again (0 errors), libraries and `BasicTests` linked again and run (`proof/`). The targets are the `/fast` ones: a plain `make BasicTests` first rebuilds the generator `clang-tblgen`, which is not among the 104 units and uses a header that the patch changes.
- What moved: `RISCVVIntrinsicUtils` (`clang::RISCV`), the type traits and expression traits, `DarwinSDKInfo`, `Stack.h`, `getBinOpPrecedence` with `prec::Level`, `quoteMakeTarget`, three functions of `TargetID.cpp`. One line each in `moved.tsv`.
- 8 workers and not the 4 that the recipe gives below 16 GiB: with 4 a full run could not be expected to end in this pass. Memory, one sample a minute (`run/memory.tsv`): tool and workers together at most 6.09 GB, container without file cache at most 5.90 GB; nothing was killed. A sample can miss a short peak.

An earlier run of the same migration with another tool, `b2ec22a973c5` (branch `wip/835-standin-cure`), published 228 of 861 (26.5 %) in 34 judgments. That is another tool and front end, so this is no comparison of one change; which change made the difference is not known from this run.

## The reach rule

The run's own lines, one for each stay: `found only through what stays: 0 stay, 1 fold(s)` (before the first plan and at plan 2), `6 stay, 2 fold(s)` (plan 3), `1 stay, 2 fold(s)` (plan 4), then `0 stay` (plans 5, 6, 7). **It held 7 units** (`stayer_census.pinned_by_class.reach`: 7):

- at plan 3, through `SourceLocation`: `operator!=`, `<`, `<=`, `>`, `>=`; through `DiagnosticsEngine`: `scanSourceForDependencyDirectives`;
- at plan 4, through `SanitizerMask`: `expandSanitizerGroups`.

**It did not hold `operator==(SourceLocation, SourceLocation)`**, which has the same parameters as `!=`. That one gap is the largest cause of all; see `top-causes.md`, 1.

## Rejected rows, judgments 2 and 4

`rejected-rows.tsv`. The judgment that accepted the most readers is 14, with 104 of 104: it has no rejected reader and so no rows. At judgments 2 and 4 the groups are **the same as in the reference**: 261 and 353 groups, the same places and kinds, the same number of readers in each. So nothing between the two tools changed what is rejected there.

**Names that `clang/Basic/LLVM.h` imports: no reader is lost for one, 0 of 104.** Looked for: its 25 `using llvm::` names (`StringRef`, `raw_ostream`, `SmallVector`, `cast`, ...) in the first error of every reader that does not parse, all 14 judgments; in every error that the tool keeps for the judgments after which something stays (2, 4, 6, 8, 10, 12); and as the place of a not-waived row at judgments 2 and 4. What this does not say: a reader whose errors the tool did not keep in full, at an odd judgment, is known by its first error only.

What the largest groups are: for the 20 places with the most readers whose row is on a `DeclRefExpr`, at judgment 2 and at judgment 4, one reader each was compared field by field (`lookups-judgment-2.tsv`, `-4.tsv`). In all 40 **the only difference is that functions of `clang` joined the lookup set of an operator in an LLVM template**: none left, every other field is equal. Cause 2 in `top-causes.md`.

At judgment 4, for 23 of the 82 rejected readers the placed rows do not add up to the tool's own count of keys; in the reference it is 23 as well.

### The 20 largest groups

Judgment 2:

| place | kind | readers here | readers, reference |
|---|---|---|---|
| `llvm/Support/ErrorOr.h:184` | changed DeclRefExpr | 34 | 34 |
| `llvm/Support/ErrorOr.h:266` | changed DeclRefExpr | 34 | 34 |
| `llvm/ADT/DenseMap.h:1070` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:1151` | changed CXXThisExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:1303` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:311` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:392` | changed CXXThisExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:511` | changed CXXThisExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:521` | changed CXXThisExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:731` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/DenseMap.h:751` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:0` | removed  | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:148` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:152` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:155` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:156` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:159` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:163` | changed DeclRefExpr | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:167` | changed declarations | 32 | 32 |
| `llvm/ADT/PointerIntPair.h:169` | added static_assert | 32 | 32 |

Judgment 4:

| place | kind | readers here | readers, reference |
|---|---|---|---|
| `llvm/Support/raw_ostream.h:427` | changed DeclRefExpr | 62 | 62 |
| `llvm/Support/raw_ostream.h:789` | changed DeclRefExpr | 62 | 62 |
| `llvm/ADT/Hashing.h:366` | derived_changed DeclStmt | 61 | 61 |
| `llvm/Support/Error.h:1289` | changed DeclRefExpr | 58 | 58 |
| `llvm/ADT/DenseMap.h:1070` | changed DeclRefExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:1151` | changed CXXThisExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:1303` | changed DeclRefExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:311` | changed DeclRefExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:392` | changed CXXThisExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:511` | changed CXXThisExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:521` | changed CXXThisExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:731` | changed DeclRefExpr | 53 | 53 |
| `llvm/ADT/DenseMap.h:751` | changed DeclRefExpr | 53 | 53 |
| `llvm/ADT/PointerIntPair.h:0` | removed  | 52 | 52 |
| `llvm/ADT/PointerIntPair.h:148` | changed DeclRefExpr | 52 | 52 |
| `llvm/ADT/PointerIntPair.h:152` | changed DeclRefExpr | 52 | 52 |
| `llvm/ADT/PointerIntPair.h:155` | changed DeclRefExpr | 52 | 52 |
| `llvm/ADT/PointerIntPair.h:156` | changed DeclRefExpr | 52 | 52 |
| `llvm/ADT/PointerIntPair.h:159` | changed DeclRefExpr | 52 | 52 |
| `llvm/ADT/PointerIntPair.h:163` | changed DeclRefExpr | 52 | 52 |

## Files

- `top-causes.md`: the five causes that hold the most.
- `judgments.tsv`, `not-parsed.tsv`, `rejected-rows.tsv` (judgments 2 and 4), `holds-by-cause.tsv`, `moved.tsv`, `lookups-judgment-*.tsv`, `progress.md`.
- `run/`: `migrate.log`, `summary-cut.json` (long lists cut and marked), `memory.tsv`, `final.patch`. `proof/`: the rebuild and `BasicTests` before and after.
- `aliases.tsv`, `aliases-by-directory.tsv`: step 0. `scripts/`: how each file was made.
