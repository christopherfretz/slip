all of clang, twenty names renamed, 7 hand edits, unreviewed cures `work/wp-1105-qualified-name-in-a-macro-body`, `work/wp-1107-directive-decided-by-its-own-readers`, `work/wp-1106-dependent-qualified-call-without-a-movement`, `work/wp-1104-unplaced-row-under-the-digest`, 1,242 units, 64 CPUs, tool main e32498b47e93 + C2 79a20e281c68 + C1 f8059c6fd4eb + C3 adc416fb67d5 + C4 a0cda2d4e982 (front end b8bfcb5d3db7), one judgment: judgment y at minute 109.1 (began 79.2); ended by itself y (exit 1, stop conflicts); list y: 6,723 items, 1,163 roots, conflicts 0, gaps 6,723 (spelling 6,723, proof 0); readers accepted 500, refused 0, image not parsed 742; parsing units with an equal digest 500 of 500; stayers 1 of 14,495; workers 34; peaks 12.6 GiB (top process) / 55.7 GiB (all processes, sampled)

Every figure is from ONE run with four unreviewed cures: WP-1104, WP-1105, WP-1106, WP-1107 (below: C4, C2, C3, C1), and seven unreviewed hand edits. A *reading* is what I conclude from code and counts; no second run tested it. Places are relative to `clang/include/clang` or `clang` where the folder is clear.

**What is behind the five first errors: mostly the first of them again.**

- **624 of the 742 images that do not parse still fail first at a kept `using namespace clang;`** (C1). 660 of the 928 directives are kept (917 before).
- **All 660 have the same single cause in their records:** the directive finds an entity that the plan does not know, such as `llvm::StringRef` through the using-declarations of `Basic/LLVM.h`. None of the 268 retargeted directives finds one.
- **116 images fail at one new place**, `ASTMatchersMacros.h:410`. The qualified name there is split by a line continuation, and the plan refuses it as `comment_in_name`.
- **The last two images:** one more kept directive (`clang::driver`), and one real name clash (`Diagnostic`, `DiagnosticsYamlTest.cpp:46`).
- C3, C4 and C5 block no image and no reader. Every image that parses is accepted, all 500 with an equal digest.

## (b) Beside the fourth pass

| | Fourth pass | This pass |
|---|---|---|
| Readers accepted | 165 | 500 |
| Readers refused, image parses | 23 | 0 |
| Images that do not parse | 1,054 | 742 |
| Parsing units with an equal digest | 187 of 188 | 500 of 500 |
| Stayers | 1 | 1 |
| Items | 7,678 | 6,723 |
| Roots | 1,357 | 1,163 |
| Conflicts | 2 | 0 |
| Edits in the image | 175,990 | 170,640 |
| Judgment, from minute to minute | 76.4 to 89.3 | 79.2 to 109.1 |
| Judgment, wall minutes | 12.1 | 28.8 |
| Workers in the judgment, most | 33 | 34 |
| Peak of the top process, GiB | 12.7 | 12.6 |
| Peak of all processes, GiB, sampled | 60.4 | 55.7 |

The two passes do not have the same source: this one has two more renamed names and the hand edits. So the difference is that of all changes together.

## (c) Each of C1 to C5

No cure was left out.

| First error | Fourth pass | This pass |
|---|---|---|
| `expected namespace name` | 522 | 624 |
| `no member named 'clang' in the global namespace` | 222 | 116 |
| `expected identifier` (`Analyses.def`) | 134 | 0 |
| `use of undeclared identifier 'clang'` | 93 | 1 |
| invalid operands, `uint64_t` and `CharUnits` | 78 | 0 |
| `createHTMLDiagnosticConsumer` does not match (`Analyses.def`) | 3 | 0 |
| no matching `abs` | 1 | 0 |
| `MacroDefinitionRecord` is ambiguous | 1 | 0 |
| `Diagnostic` is ambiguous | not seen | 1 |

The first count grew because images that stopped earlier at another error now get as far as their own directive.

### C1, `using namespace clang;`: in part

| The directive names | Retargeted | Kept | Fourth pass: kept |
|---|---|---|---|
| `clang` itself, in a file that a unit reads | 268 | 660 | 917 of 928 |
| a namespace in `clang` | 333 | 8 | 6 of 341 |

**The cause, from the records of all 928 directives** (`analysis/directives.md`, made by `reach/`):

| Directives | The image | What the records show |
|---|---|---|
| 660 | kept | found through the directive: an entity not known to the plan; nothing else |
| 268 | retargeted | nothing that stays |

- There are only 40 such entities. All are in `llvm` or `std`, none in `clang`: `llvm::StringRef` (407 directives), `dyn_cast` (300), `cast` (203), `isa` (202), `SmallVector` (191), `ArrayRef` (170), `SmallString` (161) and so on.
- Most come through the using-declarations of `clang/Basic/LLVM.h` (`using llvm::StringRef;`, line 73). In a few a member belongs to an outside class, for instance `Registry` or `std::vector`.
- `Sides::stays` in `crates/slip_reduce/src/directives.rs` counts an entity that the plan does not know as a stayer. `decide` keeps a directive as soon as one entity found through it stays.
- *Reading:* only an entity declared in the nominated namespace or below it should count as a stayer there. An entity of `llvm` is found after the move as well. No other condition holds for any of the 660, so all of them would then be retargeted. Not run.
- Of the 8 kept directives for a deeper namespace, 6 show the same cause (`llvm::json::Object`, `SmallVectorImpl`, `std::vector` and others).
- **The other 2 are wrong text that the tool wrote.** In `RetainCountChecker.cpp` and `RetainCountDiagnostics.cpp` the source has `using namespace ento;` and the image has `using namespace ::clang::ento;`. The reason was not looked up. No image fails there first, because a kept directive stands before it.

### C2, `::clang::` in a macro body: its two places are written, one new place is not

- `RecursiveASTVisitor.h:631` and `ASTMatchersMacros.h:234`: the image names `::llvm::`. No image fails there.
- **New: `ASTMatchersMacros.h:410`, 116 images by first error, 117 readers of the root**; line 370 has the same form and is a later error.

```cpp
  extern const ::clang::ast_matchers::internal::                               \
      TypeTraversePolymorphicMatcher<
```

- All 117 readers refuse the place with `comment_in_name` (`crates/slip_plan/src/spell.rs`). The plan counts two places with that reason.
- *Reading:* a backslash and a newline between the parts of a name are taken like a comment, which an edit must not remove. A cure would let a line continuation pass.
- 46 of the 116 images also have a kept directive, so curing this place alone frees at most 70.

### C3, `clang::subsumes`: cured

`SemaConcept.h:277` is written as `::llvm::subsumes`. 0 images fail there (92 before). In the list: no item. The plan's own 142 reports for this place say `anchor_unnamed`; the text comes from the later step.

Movement states by reader, first round (`m4.rq.movement.<reason>`; the later rounds are left out as asked):

| State | Readers |
|---|---|
| `whole_renamed` | 1,045 |
| `has_movement` | 183 |
| `nothing_moves` | 14 |

No other reason occurs.

### C4, readers held back with an equal digest: cured

Readers `undecided` and not accepted: **0** (22 before). The tool's digest table, all 1,242 readers:

| By the records | Digest equal | Digest unknown |
|---|---|---|
| accepted | 24 | 0 |
| undecided | 329 | 0 |
| refused | 147 | 742 |

So 147 readers that the records alone would refuse are accepted on the digest. This is the part that a review of C4 should look at first. Their records: `analysis/extras.md`.

### C5, the hand edits: no image fails first at any of them

- `Analyses.def`, `CharUnits`, `abs` in `CommentSema.cpp`, `MacroDefinitionRecord`: 0 images. `DomTreeNode_clang` and `SourceMgr_clang`: in no item. Both conflicts of the fourth pass are gone.
- `Analyses.def` still has 11 later errors, all in `AnalysisConsumer.cpp` (`undeclared identifier 'PD_HTML'`), after that file's kept directive. *Reading:* consequences of C1.
- **More of this kind is likely.** `lib/Sema/SemaLookup.cpp:4529` has `abs(...)` with no matching function, as hand edit 2, hidden behind a kept directive.

### `place_read_two_ways`: 557, as before

509 in `StmtNodes.inc`, 30 in `StmtDataCollectors.inc`, 8 in `NodeNames.h`, 6 in `CloneDetection.cpp`, 3 in `CodeGenPGO.cpp`, 1 in `WatchedLiteralsSolverTest.cpp`. None is the first error of an image, but 14 readers are named in these items, and all 14 fail to parse. **They are the next thing behind C1:** the place keeps the plain name, which some reader of the list then does not find.

## (d) The list

- `counts.py --summary --conflicts` in full: `analysis/counts.txt`. Every item by class and kind: `analysis/listing.md`.
- All 6,723 items are gaps of class `spelling`: 1,163 roots and 5,560 later errors. No conflict, no proof gap. The list after the judgment and the final list have the same item ids.

| Items | Roots | Kind |
|---|---|---|
| 2,103 | 1 | `sema_undeclared_var_use` |
| 1,113 | 0 | `sema_member_def_no_match` |
| 1,023 | 602 | `parse_expected_namespace_name` |
| 885 | 0 | `sema_unknown_typename` |
| 557 | 557 | `place_read_two_ways` |
| 471 | 0 | `sema_ovl_no_viable_member_function_in_call` |
| 414 | 0 | `parse_expected_unqualified_id` |
| 86 | 0 | `parse_expected_expression` |
| 10 | 1 | `sema_ambiguous_reference` |
| 9 | 1 | `sema_no_member` |
| 1 | 1 | `opening_not_written` |
| 51 | 0 | 14 other kinds |

- **Refused readers whose image parses: none.** The 742 others are refused for `image: UnitHasErrors`, the only digest reason.
- **Units with a DIFFERENT digest: none.**
- **The stayer:** `clang::dataflow::test::SolverTest`, a pin from `SolverTest.h:17`, `stay_not_honoured`, as before.
- **The steps file:** 3,849 items have a proposed step, each a `stay`, which works around the gap; 2,874 items have none.

### First errors, all units, by group

The 616 different pairs of text and place, each with its source line, image line and class: `analysis/first-errors.md`. (a) is a name clash of the move, (b) a wrong text that Slip kept or wrote, (c) a missing hand edit.

| Images | Group | Class |
|---|---|---|
| 624 | a kept `using namespace clang;`, at 613 places | (b) |
| 116 | `ASTMatchersMacros.h:410`, a split name kept | (b) |
| 1 | `MultilibTest.cpp:23`, `using namespace clang::driver;` kept | (b) |
| 1 | `DiagnosticsYamlTest.cpp:46`, `Diagnostic` is ambiguous | (a) |

- **The clash:** the file has `using namespace llvm;` and `using clang::tooling::Diagnostic;`. After the move `clang::Diagnostic` is `llvm::Diagnostic`, so the plain name finds both. The list calls it a gap of spelling, not a conflict.
- No first error is of class (c).
- 572 of the 624 images have no stored error but those that say `clang` is gone. Errors after a lost directive hide others, so this does not say that 572 would parse.

### The most frequent first errors, with one example each

There are only four places with more than one image; the rest have one image each. So the 15 most frequent are these and eleven of the single ones, all kept directives (`analysis/first-errors.md`, from the top).

| Images | First error | Place | Source line = image line |
|---|---|---|---|
| 116 | no member named 'clang' in the global namespace | `ASTMatchersMacros.h:410` | `extern const ::clang::ast_matchers::internal:: \` |
| 5 | expected namespace name | `lib/AST/ExprConstShared.h:24` | `using namespace clang;` |
| 5 | expected namespace name | `unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h:11` | `using namespace clang;` |
| 4 | expected namespace name | `Analysis/RetainSummaryManager.h:30` | `using namespace clang;` |
| 1 | expected namespace name | 610 places, for instance `lib/APINotes/APINotesManager.cpp:29` | `using namespace clang;` |
| 1 | reference to 'Diagnostic' is ambiguous | `DiagnosticsYamlTest.cpp:46` | `static Diagnostic makeDiagnostic(StringRef DiagnosticName,` |
| 1 | use of undeclared identifier 'clang' | `MultilibTest.cpp:23` | `using namespace clang::driver;` |

### The 25 roots that block most readers

Each has one item in full with its source lines in `analysis/fourth.md`, part 6, under the same number. Every cause is a reading.

| # | Readers | Place | Cause |
|---|---|---|---|
| 1 | 117 | `ASTMatchersMacros.h:410` | C2's new place: a line continuation in the name |
| 2 to 6 | 6 each | `Basic/NodeNames.h:21`, `:25`, `:19`, `:22`, `:26` | `place_read_two_ways`: one macro argument needs `::llvm::X` in one reading and `X` in another |
| 7 | 5 | `lib/AST/ExprConstShared.h:24` | C1's remainder |
| 8 | 5 | `CallbacksCommon.h:11` | C1's remainder |
| 9 | 4 | `Analysis/RetainSummaryManager.h:30` | C1's remainder |
| 10 to 25 | 4 each | `StmtNodes.inc:836`, `:830`, `:824`, `:818`, `:812`, `:806`, `:800`, `:794`, `:866`, `:852`, `:774`, `:1580`, `:588`, `:582`, `:624`, `:566` | as 2 to 6; in addition one reader declares or pastes the name, so it must stay plain |

Behind the first root no single root blocks more than 6 readers. C1's remainder is wide, not deep: 602 roots, nearly all with one reader.

### What may come next (readings, each in one reader, hidden today)

| Place | Error | Class if it remains |
|---|---|---|
| `lib/Sema/SemaLookup.cpp:4529` | no matching `abs` | (c) |
| `lib/Driver/SanitizerArgs.cpp:608` | no matching `toString`; `llvm::toString(Error)` exists | (a) or (c) |
| `DependencyScanningWorker.cpp:304`, `ModuleDepCollector.cpp:37`, `ClangScanDeps.cpp:173` | invalid operands, `ScanningOptimizations` | (b) |
| `tools/libclang/CIndex.cpp:6472` | invalid operands, `CXCursor` | (b) or (c) |
| `lib/Driver/Multilib.cpp` | `MissingTrait<std::vector<...FlagMatcher>>` | (b) |

Every item of a rare kind, with its place: `analysis/behind.md`.

## (e) If there is no final list

Does not apply: the run ended by itself with a list.

## (f) Time and memory by step

| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Fourth: from minute | Fourth: wall, s | Fourth: CPU s a unit | Wall / fourth |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 676 | 33.4 | 64 | 33 | 0.0 | 648 | 31.5 | 1.04 |
| survey, read | 11.3 | 56 | - | - | 644 | 10.8 | 56 | - | 1.00 |
| survey, placements: discover | 12.2 | 177 | 8.7 | 64 | 954 | 11.8 | 169 | 8.3 | 1.05 |
| survey, placements: check | 15.2 | 172 | 8.4 | 64 | 1048 | 14.6 | 165 | 8.1 | 1.04 |
| survey, placements: rediscover | 18.1 | 28 | 7.4 | 64 | 1056 | 17.3 | 27 | 7.1 | 1.04 |
| survey, with placements | 18.5 | 565 | 27.5 | 64 | 1056 | 17.8 | 552 | 26.7 | 1.02 |
| fold 1 | 27.9 | 23 | - | - | 1285 | 27.0 | 23 | - | 1.00 |
| plan, placements: discover | 28.3 | 242 | 11.9 | 64 | 1285 | 27.4 | 234 | 11.6 | 1.03 |
| plan 1 | 32.4 | 675 | 33.2 | 64 | 1308 | 31.3 | 649 | 31.9 | 1.04 |
| plan 1, read | 43.6 | 36 | - | - | 3066 | 42.1 | 37 | - | 0.97 |
| reduce 1 | 44.2 | 37 | - | - | 4196 | 42.7 | 37 | - | 1.00 |
| plain map | 44.9 | 406 | 18.1 | 63 | 4019 | 43.3 | 390 | 17.4 | 1.04 |
| plain map, read 1 | 51.6 | 2 | - | - | 4301 | 49.8 | 2 | - | 1.00 |
| fold 2 | 51.6 | 26 | - | 64 | 4122 | 49.9 | 23 | - | 1.13 |
| plan, placements: discover | 52.1 | 241 | 11.9 | 64 | 3873 | 50.2 | 235 | 11.6 | 1.03 |
| plan, placements: check | 56.1 | 154 | 7.6 | 64 | 3813 | 54.1 | 148 | 7.3 | 1.04 |
| plan 2 | 58.7 | 695 | 33.7 | 64 | 3697 | 56.6 | 666 | 32.1 | 1.04 |
| plan 2, read | 70.2 | 37 | - | - | 5488 | 67.7 | 37 | - | 1.00 |
| reduce 2 | 70.9 | 38 | - | - | 5784 | 68.3 | 38 | - | 1.00 |
| plain map, read 2 | 71.5 | 4 | - | - | 5785 | 69.0 | 4 | - | 1.00 |
| definition sets, re-read 1 | 71.6 | 11 | 11.2 | 1 | 5785 | 69.0 | 12 | 11.5 | 0.92 |
| image 1 | 71.8 | 447 | - | - | 9504 | 69.2 | 432 | - | 1.03 |
| judgment 1 | 79.2 | 1726 | 30.0 | 34 | 9504 | 76.4 | 729 | 14.0 | 2.37 |
| judgment 1, read | 108.0 | 71 | - | - | 11188 | 88.6 | 45 | - | 1.58 |
| compiled comparison 1 | 109.1 | 34 | - | - | 8965 | 89.3 | 46 | - | 0.74 |
| list 1 | 109.7 | 31 | - | - | 8514 | 90.1 | 41 | - | 0.76 |
| publication | 110.2 | 14 | - | - | 5555 | 90.8 | 13 | - | 1.08 |

- **Only the judgment is much slower: 1,726 s against 729 s.** 335 more images parse, and only an image that parses is compared, so one reader costs 30.0 s of CPU instead of 14.0 s. That link is a reading.
- The other long steps took 2 to 5 % more.
- **Steps the top process does alone: 858 s = 14.3 minutes** (836 s before). The largest is `image 1`, 447 s.

### Workers over the judgment

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 23.5 | 34 | 1.4 | 19.3 |
| 2 to 4 | 22.8 | 25 | 2.0 | 27.6 |
| 4 to 6 | 23.0 | 26 | 2.4 | 24.6 |
| 6 to 8 | 24.2 | 27 | 2.2 | 28.0 |
| 8 to 10 | 22.2 | 28 | 2.2 | 27.9 |
| 10 to 12 | 22.7 | 24 | 2.4 | 28.7 |
| 12 to 14 | 22.6 | 24 | 2.2 | 28.4 |
| 14 to 16 | 21.8 | 25 | 2.7 | 31.2 |
| 16 to 18 | 23.4 | 26 | 2.8 | 28.1 |
| 18 to 20 | 22.4 | 26 | 2.5 | 29.9 |
| 20 to 22 | 23.2 | 28 | 2.3 | 31.8 |
| 22 to 24 | 22.9 | 24 | 3.0 | 32.1 |
| 24 to 26 | 21.0 | 26 | 3.0 | 30.5 |
| 26 to 28 | 13.8 | 17 | 2.5 | 31.8 |
| 28 to 30 | 3.8 | 6 | 2.2 | 20.7 |

### Starts that waited for the memory budget

| Step | From minute | Starts that waited | Waited, s in all | Fourth pass |
|---|---|---|---|---|
| plain map | 44.9 | 846 | 372 | 850 starts, 358 s |
| judgment 1 | 79.2 | 883 | 1,604 | 886 starts, 700 s |

Two `discover` steps had 24 and 14 more, of a few seconds.

- **The judgment still uses about a third of the machine:** 21.6 workers in the mean on 64 CPUs, while all workers together held at most 22.8 GiB. *Reading:* as in the fourth pass, the estimate for a start is above what a worker needs.
- One worker: middle 0.6 GiB, largest 3.0 GiB (2.0 before).
- The highest sample of all processes was 55.7 GiB, in plan 2; the container's, less its file cache, 60.9 GiB. Nothing was killed for memory, and no unit was started again.

Memory of every step: `analysis/steps.md`.

## (g) What was not measured

- **Whether a narrower rule for C1 retargets the 660 directives**, and how many of those images then parse. This is the next question, and the later errors above are only hints at the answer.
- Whether a line continuation is the only reason at `ASTMatchersMacros.h:410` and `:370`. Lines 435, 437 and 438 also still say `::clang`; not looked at.
- Why the image writes `::clang::ento` for `ento`.
- Each cure on its own. All four ran together, with the hand edits, and the gain cannot be split between them.
- Whether accepting the 147 readers that the records refuse is right. The digest is equal; nobody checked it another way.
- Any spread: one run. No build of the moved tree.

## Files

| Path | What it is |
|---|---|
| `HAND-EDITS.md`, `hand/` | the hand edits, each with its reason and its patch |
| `trial/` | the trial of 34 units before the run |
| `analysis/` | every table in full; `sites.md` has the plan's records at the four places of C2 and C3 |
| `fifth.py`, `first.py`, `site.py`, `behind.py`, `collect.sh` | the scripts of the tables |
| `reach/` | the reader of the directive records and the table of C1's cause |
