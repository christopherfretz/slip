all of clang, twenty names renamed, 10 hand edits, unreviewed cures `work/wp-1114-directive-unknown-entity` at c01b660e760e and `work/wp-1113-macro-body-name-used-inside` at 268d29292c21, 1,242 units, 64 CPUs, tool main 82e1d18d8a1e (front end 4e74e6cc8194), one judgment: judgment n (began at minute 76.2, 938 of 1,242 readers done when it was stopped); ended by itself n (exit 143, stop: the script's limit, minute 125.1); published n; list n: items, roots, conflicts, gaps and items without a step not known; readers accepted and refused not known (no list), image not parsed 16, no verdict 306 (304 not judged, 2 judged without one); parsing units with an equal digest 917 of 922, the other 5 equal in the core; stayers 1 of 14,495; workers 24; peaks 11.9 GiB (top process) / 52.7 GiB (all processes, sampled)

Every figure is from ONE run with two unreviewed cures (WP-1114, WP-1113) and ten unreviewed hand edits. What was done after the run was stopped is marked **after the stop** and is not part of the first line. A *reading* is what I conclude from code and counts. Places are relative to `clang`.

**What is behind the 742 images of the fifth pass: very little.**

- **922 of the 938 judged images parse, 16 do not** (fifth pass: 500 and 742 of 1,242). No digest is different.
- **After the stop** the other 304 images were judged from the same stored image: 301 parse, 3 do not. So of all 1,242 images 1,223 parse and **19 do not**.
- **The 19 have five causes.** Ten come from one test fixture that does not move, five from one header, four from three name clashes.
- **Five more hand edits make all 19 parse** (`hand/next/`; after the stop: the 54 units that read an edited file, the 19 among them, 0 with errors, in the source and in a copy of the image). In that copy the directives of the nine tests are written by hand as a retargeted one is: the edits remove what keeps them, but no run has shown that the tool then writes them.
- **Two readers would still hold back a migration:** their images parse with an equal digest, but the job's own reading of the unchanged source had another digest than the map. They count as readers without a verdict, and nothing is published while there is one. No hand edit helps.
- **The run was too short, not stuck.** More images parse, so a reader costs twice the CPU, and only 20 workers ran on 64 CPUs. At that pace the judgment needs about 65 minutes and the run about 146.

**What is left before a run that publishes:** the five hand edits, a second judgment of any reader that has no verdict, and a longer limit or more workers. What a list would still add is not known.

## (b) Beside the fifth pass

| | Fifth pass | This pass |
|---|---|---|
| Readers judged | 1,242 | 938, and 304 after the stop |
| Readers accepted | 500 | not known: no list |
| Readers refused | 0 | not known: no list |
| Images not parsed | 742 | 16 of 938; 19 of 1,242 with those after the stop |
| Parsing units with an equal digest | 500 of 500 | 917 of 922; 5 equal in the core; 0 different |
| Stayers | 1 of 14,495 | 1 of 14,495 |
| Items | 6,723 | no list |
| Roots | 1,163 | no list |
| Edits in the image | 170,640 | not written out; `image 1` started from 13,276 edits of the plan |
| Judgment, from minute to minute | 79.2 to 109.1 | 76.2 to the stop at 125.1 |
| The run, minutes | 110.5 | 125.1 (stopped) |
| Workers in the judgment, most | 34 | 24 |
| Peak of the top process, GiB | 12.6 | 11.9 |
| Peak of all processes, GiB, sampled | 55.7 | 52.7 |

*Reading:* the fifth pass accepted all 500 readers that parsed with an equal digest. By the same rule the 915 with an equal digest and a comparison would be accepted here, and the 5 that are equal in the core as well (WP-982: only the text of strings differs). Without a list nobody decided that.

The two passes do not have the same source or the same tool: this one has three more hand edits and a later `main`.

## (c) Each cause

No branch was left out.

| | Fifth pass | This pass |
|---|---|---|
| `using namespace clang;` kept | 660 of 928 | **10 of 928** |
| Images that fail first at a directive | 624 | 12 of 938 judged; 14 of 1,242 with those after the stop |
| Images that fail first at `ASTMatchersMacros.h` | 116 | 0 |
| `place_read_two_ways` items | 557 | no list; one is behind `WatchedLiteralsSolverTest.cpp`, below |
| `stay_spreads` items, `stay_roots_total`, `stay_followers_total` | not in its report | no list and no summary |
| `released_by_digest` readers and rows | not in its report | no list and no summary |

What the records of the ten kept directives say (`analysis/directives.md`):

| Kept | Why | Where |
|---|---|---|
| 9 | Kiln's list has the namespace `clang::dataflow`, and a fixture in `clang::dataflow::test` stays | nine tests in `unittests/Analysis/FlowSensitive` |
| 1 | Kiln's list is not exact (`DependentName`) | `lib/AST/ExprConstShared.h:24` |

- **The directive cure does what it is for.** 655 records of retargeted directives find an entity that stays or that the plan does not know. In the fifth pass that was the one cause of all 660 kept directives.
- **The hand edit of `ASTMatchersMacros.h` holds.** No image fails there any more.

## (d) The list

There is none: the run was stopped in its judgment, so `counts.py` has only the times (`analysis/counts.txt`). The tables below are read from the verdict that the store holds for each judged reader (`shards.py`, `judged.py`; in full in `analysis/judged.md`).

### The judged readers

| Readers | The image | Verdict of the comparison | Outcome digest |
|---|---|---|---|
| 905 | parses | mismatch | equal |
| 10 | parses | verified | equal |
| 5 | parses | mismatch | equal in the core |
| 2 | parses | none: the source's digest changed | equal |
| 16 | does not parse | none | unknown |

`mismatch` is not a refusal under `--outcome-digest only`: the digest decides. All 5,803,610 live rows of the 922 are equal, 10 of them in the core only.

### Images that do not parse: every first error

| Images | First error | Source line | Cause | What it is |
|---|---|---|---|---|
| 9 (2 after the stop) | expected namespace name | `using namespace clang;` in nine tests, such as `TransferTest.cpp:40` | R1 | tool gap; hand edit `0012` |
| 1 (after the stop) | use of undeclared identifier `SolverTest` | `WatchedLiteralsSolverTest.cpp:22` | R1 | the same |
| 5 | expected namespace name | `lib/AST/ExprConstShared.h:24`: `using namespace clang;` | R2 | tool gap; hand edit `0011` |
| 2 | reference to `Value` is ambiguous | `ClangScanDeps.cpp:504`, `CXExtractAPI.cpp:103`: `Value(std::move(Obj))` | R3 | hand edit `0014` |
| 1 | reference to `deref` is ambiguous | `StencilTest.cpp:288`: `deref(Id)` | R4 | hand edit `0015` |
| 1 | no matching function for call to `toString` | `SanitizerArgs.cpp:608`: `toString(S)` | R5 | hand edit `0013` |

There are fewer than 15 different ones, so this is all of them. With the five edits nothing else came up in these units.

### R1: a typed googletest fixture does not move (10 images)

`SolverTest` in `SolverTest.h` is the one stayer, as in every pass before. Two things follow.

1. **The fixture stays.** `small/typed-fixture` shows it in 22 lines: a typed, parameterized suite with a member specialized outside the class. Its name is an argument of `INSTANTIATE_TYPED_TEST_SUITE_P`, which also pastes it into other names, so one place needs two texts (`place_read_two_ways`) and the class is pinned (`stay_not_honoured`). Four judgments do not help.
2. **Nine tests that never read the fixture keep their directive for it.** The rule of WP-1114 asks whether anything below a listed namespace stays in the whole plan, not whether the unit itself still has a `clang` to name. `small/nested-stayer` shows it in four files: with one judgment nothing is published, with four the second image is.

- **Hand edit (`hand/next/0012`):** the fixture and its instantiation go to a namespace outside `clang`, with two using-directives. Nothing of `clang` stays then. `small/typed-fixture-outside` is published in one judgment.
- **Gap of the tool:** keep the directive only if the old namespace is still declared in each unit that reads it.

### R2: a header's directive is kept for a list that is not exact (5 images)

`lib/AST/ExprConstShared.h` declares two classes of `clang` and then says `using namespace clang;`. Kiln's list for it has the gap `DependentName`: a dependent name for which no lookup at the definition is recorded (`using_directive_witnesses.rs`, `dependent_entry` and `row`). WP-1114 names this limit and says that a run with more judgments can ask about the new name.

- **Hand edit (`0011`):** no directive, and `clang::` before the two names. The readers have directives of their own.
- **No small program:** three tries did not give a list with that gap.

### R3 and R4: a plain name becomes ambiguous (3 images)

- `Value` is `llvm::json::Value` by a directive for `llvm::json`. The moved unit also has `using namespace llvm;`, which finds `llvm::Value`.
- `deref` is `clang::transformer::deref` by a directive. After the move `llvm::deref` of `STLExtras.h` is found too.
- **Hand edits (`0014`, `0015`):** write the namespace. They are of the same kind as hand edit 10, `Diagnostic`. A `rename` step cannot help with `Value`, for both names are of `llvm`.

### R5: the new namespace hides a global function (1 image)

The file's own static `toString` is called in members of `driver`. After the move the lookup stops at `llvm::toString` of `Error.h`. Hand edits 2 and 9 (`abs`) are of the same kind. **Hand edit (`0013`):** `::toString` at the seven calls.

### Units whose digest is not equal

None is different. Five tests are equal in the core, in ten functions, all with `spelled_text` only: `AttrTest.cpp`, `ASTMatchersNodeTest.cpp`, `TypePrinterTest.cpp`, `ExternalSemaSourceTest.cpp` and `ASTMatchersNarrowingTest.cpp`. googletest puts the text of an argument such as `clang::AttributeCommonInfo::AS_Keyword` into its message, and the move changes that text. The rows are in `analysis/judged.md`.

### R6: two readers without a verdict

| Reader | The one digest that differs | In the map | In the job |
|---|---|---|---|
| `lib/Driver/ToolChains/Gnu.cpp` | declared, of `lib/Driver/ToolChains/Gnu.h` (117 units) | `82b14fb4ff63` | `37c25f656f6a` |
| `lib/Sema/ParsedAttr.cpp` | derived, of `AttrParsedAttrImpl.inc` (2,524 units) | `84ea038e677c` | `7e39231ca6ac` |

A judging job reads the unchanged source again and compares its digests with the map's. For these two readers one digest of some hundreds was not the same, so the verdict is `unverifiable` (WP-1072), although the outcome digest is equal. 920 other readers that parse had no such difference.

- **After the stop** both units were read twelve times with fresh stores: every reading gave the map's value. So the odd value is the job's.
- `Gnu.cpp` is also unusual in the map: the 33 other tool-chain units that were looked at have `29085ca1c658` for the same header.
- **Also after the stop** both were judged six times more with the same image, next to two other units. All six times both had a verdict, so the odd value is rare and did not come back.
- **Gap of the tool:** the digest of an unchanged source is not always the same. What changes it is not found. The cure for a run is to judge such a reader again; no hand edit and no step helps.

## (e) Where the run stopped

In `judgment 1`, 2,932 s after it began. There is no `conflicts.judgment-1.json`: that file is written after the judgment. The last lines of the log:

```
[judgment 1] 924 of 1242, 19 running, 2880 s, top process 8756 MiB
[judgment 1] 930 of 1242, 21 running, 2910 s, top process 8756 MiB
interrupted in [judgment 1] after 2931.6 s
signal 15: killed 20 child process(es), returned 19 jobserver token(s)
```

**After the stop** the 304 readers without a verdict were judged with `slip verify` on a copy of the store: the same plan, the same image, no second attempt at the run. It took 14 minutes. It says only whether an image parses. Its comparison is of no use: it is made with the map of the survey, which was read with other options, and 300 of the 304 say so (`analysis/left.md`).

## (f) Time and memory by step

| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Fifth: from minute | Fifth: wall, s | Fifth: CPU s a unit | Wall / fifth |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 646 | 31.8 | 64 | 34 | 0.0 | 676 | 33.4 | 0.96 |
| survey, read | 10.8 | 56 | - | - | 648 | 11.3 | 56 | - | 1.00 |
| survey, placements: discover | 11.7 | 171 | 8.4 | 64 | 959 | 12.2 | 177 | 8.7 | 0.97 |
| survey, placements: check | 14.6 | 166 | 8.1 | 64 | 1054 | 15.2 | 172 | 8.4 | 0.97 |
| survey, placements: rediscover | 17.3 | 27 | 7.1 | 64 | 1062 | 18.1 | 28 | 7.4 | 0.96 |
| survey, with placements | 17.8 | 555 | 26.8 | 65 | 1067 | 18.5 | 565 | 27.5 | 0.98 |
| fold 1 | 27.1 | 23 | - | - | 1303 | 27.9 | 23 | - | 1.00 |
| plan, placements: discover | 27.4 | 224 | 11.0 | 64 | 1303 | 28.3 | 242 | 11.9 | 0.93 |
| plan 1 | 31.2 | 638 | 31.3 | 64 | 1319 | 32.4 | 675 | 33.2 | 0.95 |
| plan 1, read | 41.8 | 36 | - | - | 2706 | 43.6 | 36 | - | 1.00 |
| reduce 1 | 42.4 | 35 | - | - | 3933 | 44.2 | 37 | - | 0.95 |
| plain map | 43.0 | 399 | 17.8 | 64 | 3871 | 44.9 | 406 | 18.1 | 0.98 |
| plain map, read 1 | 49.6 | 2 | - | - | 3959 | 51.6 | 2 | - | 1.00 |
| fold 2 | 49.6 | 26 | - | - | 3828 | 51.6 | 26 | - | 1.00 |
| plan, placements: discover | 50.1 | 227 | 11.2 | 64 | 3322 | 52.1 | 241 | 11.9 | 0.94 |
| plan, placements: check | 53.9 | 148 | 7.4 | 64 | 3322 | 56.1 | 154 | 7.6 | 0.96 |
| plan 2 | 56.3 | 662 | 31.9 | 64 | 3260 | 58.7 | 695 | 33.7 | 0.95 |
| plan 2, read | 67.4 | 36 | - | - | 4660 | 70.2 | 37 | - | 0.97 |
| reduce 2 | 68.0 | 38 | - | - | 5098 | 70.9 | 38 | - | 1.00 |
| plain map, read 2 | 68.6 | 3 | - | - | 5034 | 71.5 | 4 | - | 0.75 |
| definition sets, re-read 1 | 68.7 | 11 | 11.4 | 1 | 5034 | 71.6 | 11 | 11.2 | 1.00 |
| image 1 | 68.8 | 445 | - | - | 8754 | 71.8 | 447 | - | 1.00 |
| judgment 1 (stopped, 938 of 1,242) | 76.2 | 2932 | 60.6 | 24 | 8756 | 79.2 | 1726 | 30.0 | - |

- **Up to the judgment the run was 3 minutes faster than the fifth pass.** The image took the same 7.4 minutes.
- **A judged reader costs 60.6 s of CPU instead of 30.0 s**, for nearly every image now parses and is compared.
- **The judgment used less than a third of the machine:** 19.7 workers in the mean on 64 CPUs. All processes together held at most 35.1 GiB of the 72 GiB budget. 678 starts waited for the memory budget, 2,928 s in all, the longest 23.7 s. In `plain map` 846 starts waited, 367 s in all.
- *Reading:* the estimate for a start is about twice what a worker needs. The middle worker had 1.5 GiB, the largest 3.3 GiB.
- **What a next run needs:** at this pace 1,242 readers take about 65 minutes, so about 146 minutes with the last steps. That is a calculation, not a measurement.
- The store is 50 GiB at the stop; 5.8 GiB of it are the verdicts.

### Workers over the judgment

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 19.8 | 22 | 2.1 | 30.3 |
| 2 to 4 | 18.8 | 21 | 2.9 | 35.1 |
| 4 to 6 | 15.4 | 16 | 3.2 | 31.8 |
| 6 to 8 | 18.8 | 22 | 3.2 | 31.3 |
| 8 to 10 | 17.5 | 19 | 2.8 | 33.8 |
| 10 to 12 | 18.8 | 21 | 2.7 | 30.7 |
| 12 to 14 | 19.9 | 22 | 2.5 | 29.9 |
| 14 to 16 | 18.8 | 20 | 2.9 | 32.7 |
| 16 to 18 | 19.8 | 21 | 3.3 | 33.7 |
| 18 to 20 | 21.2 | 23 | 3.3 | 29.9 |
| 20 to 22 | 20.9 | 23 | 2.9 | 30.1 |
| 22 to 24 | 20.2 | 21 | 3.3 | 32.8 |
| 24 to 26 | 20.8 | 23 | 3.1 | 31.1 |
| 26 to 28 | 20.9 | 23 | 3.1 | 32.3 |
| 28 to 30 | 20.8 | 24 | 2.7 | 32.1 |
| 30 to 32 | 18.3 | 19 | 2.9 | 31.2 |
| 32 to 34 | 20.2 | 23 | 2.7 | 33.5 |
| 34 to 36 | 21.4 | 23 | 2.5 | 31.4 |
| 36 to 38 | 19.9 | 22 | 2.3 | 30.4 |
| 38 to 40 | 19.8 | 23 | 2.7 | 32.0 |
| 40 to 42 | 21.1 | 23 | 2.5 | 32.1 |
| 42 to 44 | 19.8 | 22 | 2.9 | 34.4 |
| 44 to 46 | 20.7 | 22 | 2.2 | 30.2 |
| 46 to 48 | 19.6 | 22 | 2.7 | 31.4 |
| 48 to 50 | 20.0 | 21 | 2.5 | 32.8 |

Memory of every step: `analysis/steps.md` and `analysis/records.md`.

## (g) What was not measured

- **The list**, and with it the accepted and refused readers, the items, the roots and the gaps. A root that blocks no image would show only there, such as the `place_read_two_ways` items of `StmtNodes.inc` in the fifth pass.
- The digest of the 301 images that were judged after the stop.
- A run with the five next hand edits. They were only parsed: nobody knows whether the tool moves the edited source to the edited image.
- Each cure on its own, and any spread: one run.
- Step 7 (a patch, and a compile of the moved tree): the run published nothing.
- Why Kiln's list has the gap `DependentName` for `ExprConstShared.h`: not reduced.

## Files

| Path | What it is |
|---|---|
| `HAND-EDITS.md`, `hand/` | the three new hand edits of this run |
| `hand/next/` | the five edits that it asks for; not in the run |
| `small/` | the small programs; `run.sh SLIP WORK GOOGLETEST [JUDGMENTS]` |
| `trial/` | the trial of 34 units before the run |
| `analysis/` | every table in full |
| `shards.py`, `judged.py`, `left.py`, `twice.py` | read the stored verdicts of a stopped run |
| `write-image.py`, `next-edits.py` | the judged image over a copy of the tree, and the next edits there |
| `reach/` | the reader of the directive records |
