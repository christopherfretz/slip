all of clang, eighteen names renamed, 1,242 units (0 left out), 64 CPUs, tool 82e4426afef8 (front end 80acbb934e4c), one judgment: judgment y at minute 89.3 (began 76.4); ended by itself y (exit 1, stop conflicts); list y: 7,678 items, 1,357 roots, conflicts 2, gaps 7,676 (spelling 7,264, proof 412); readers accepted 165, refused 23, image not parsed 1,054, without a verdict 0; stayers 1 of 14,494; plan rounds before the judgment 2; judgment workers 33 (peak of one worker 2.0 GiB); top process peak 12.7 GiB (the tool's figure); all processes peak 60.4 GiB (sampled)

**The pass ends by itself with a list, 91 minutes after its start.** W3 and W4 work. W1 and W2 each work in part, and what they leave is why 1,054 images still do not parse. Every figure here is from one run.

- **W2 is the largest remainder.** 917 of the 928 directives that read `using namespace clang;` stay as written. 837 images have a first error that says `clang` is gone: 522 at a directive, 315 at a qualified name.
- **W1 left another file.** `StmtNodes.inc` is clean, but 137 images fail first in `Analyses.def`, where a macro argument still gets a qualified name.
- **The 22 readers that parse and are refused for the proof** are all `undecided`. 20 of them wait for the same record.

Labels used below: a *reading* is what I conclude from the code and the counts; no second run tested it. Third pass: `wide/third/REPORT.md`.

## (b) Beside the third pass's first judgment

| | Third pass | This pass |
|---|---|---|
| Readers accepted | 69 | 165 |
| Readers refused, image parses | 64 | 23 |
| Images that do not parse | 1,109 | 1,054 |
| Stayers | 3 | 1 |
| Judgment began, minute | 78.1 | 76.4 |
| Judgment was read, minute | 104.9 | 89.3 |
| Workers in the judgment, most | 36 (9 in its second judgment) | 33 |
| Peak of one judgment worker, GiB | 6.2 | 2.0 |
| Judgment, wall minutes | 26.0 | 12.1 |
| Top process peak, GiB | 19.6 (whole run) | 12.7 (whole run) |
| All processes peak, GiB, sampled | 81.4 (whole run) | 60.4 (whole run, in plan 2) |
| Edits in the first image | 194,559 | 175,990 |

- The "9 workers" of the third pass belong to its second judgment. Its first ran up to 36, so the number of workers at once did not grow.
- The third pass went on after its first judgment and peaked then. The two peaks of whole runs therefore do not compare the same steps.

## (c) Did the four cures show

### W1, a qualified name in a macro argument: in part

- `StmtNodes.inc`: 0 images have their first error there (then 576).
- **137 images** have a qualified name in a macro argument as their first error, all in `Analyses.def`: 134 at line 70 (`expected identifier`, the image writes `::llvm::PurgeStmt`) and 3 at line 29 (`::llvm::ento::createHTMLDiagnosticConsumer`).
- `place_read_two_ways`: **557 items**, all roots: 509 in `StmtNodes.inc`, 30 in `StmtDataCollectors.inc`, 8 in `NodeNames.h`, 6 in `CloneDetection.cpp`, 3 in `CodeGenPGO.cpp`, 1 in `WatchedLiteralsSolverTest.cpp`. None is in `Analyses.def`.
- The five with most readers (6 each) are `NodeNames.h:19`, `:21`, `:22`, `:25` and `:26`. One is in full in `analysis/fourth.md`, part 1.
- *Reading:* in `Analyses.def` the same argument is used by one macro to declare an enumerator (`AnalyzerOptions.h:52`, `NAME,`) and by another to name it (`CompilerInvocation.cpp`, `case NAME:`). The declaration does not seem to count as a second reading of the place, so the place gets the text that the use needs.

### W2, a directive or qualifier that names `clang`: in part

| First error | Third pass | This pass |
|---|---|---|
| `expected namespace name` | 248 | 522 |
| `use of undeclared identifier 'clang'` | 65 | 93 |
| `no member named 'clang' in the global namespace` | not reported | 222 |

The counts can grow because 576 images that stopped earlier, in `StmtNodes.inc`, now get further.

| Images | Place | Line in the source and in the image |
|---|---|---|
| 132 | `Frontend/CommandLineSourceLoc.h:126` | `using namespace clang;` |
| 5 | `lib/AST/ExprConstShared.h:24` | `using namespace clang;` |
| 3 | `Analysis/RetainSummaryManager.h:30` | `using namespace clang;` |

All 1,272 using-directives in owned files that name `clang`, source against image:

| The directive names | Retargeted | Kept |
|---|---|---|
| `clang` itself | 11 | 917 |
| a namespace in `clang`, such as `clang::driver` | 335 | 6 |

Three more, all `using namespace clang;`, are in files that no unit reads (`DirectoryWatcher` for other systems).

- *Reading:* in `decide` (`crates/slip_reduce/src/directives.rs`), a directive counts as having a stayer before it when its sample of earlier names is cut short (the sample holds 8) and any entity that stays is declared directly in the namespace, in any file. For `clang` there are such entities: 1,261 of `clang::ASTNodeKind::KindToKindId<...>`. They stay as `dependency`; `ASTTypeTraits.h:235` makes them through the unowned `llvm/Frontend/OpenMP/OMP.inc`. The answer is then "both names", and beside residents only a plain retarget is written, so the directive is kept.
- For: the eleven that were retargeted are in small files with few names of `clang` before the directive. By a simple search of the include lines, 683 of 719 kept files in `lib` do not reach `ASTTypeTraits.h` at all, so those entities are not in view there.
- The qualified names are another case: a call in a template (`SemaConcept.h:277`) and two macro bodies (`RecursiveASTVisitor.h:631`, `ASTMatchersMacros.h:234`) keep the text `clang::`.

### W3, a judgment worker reads only its own rows: yes

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 23.2 | 31 | 1.2 | 18.7 |
| 2 to 4 | 23.2 | 25 | 2.0 | 19.1 |
| 4 to 6 | 25.3 | 29 | 1.9 | 20.8 |
| 6 to 8 | 24.8 | 27 | 1.5 | 18.4 |
| 8 to 10 | 24.3 | 28 | 1.6 | 19.8 |
| 10 to 12 | 24.1 | 29 | 1.4 | 20.6 |

- One worker: median 0.5 GiB, largest 2.0 GiB. CPU for one reader: 14.0 s (then 22.7).
- **The judgment still does not use the machine.** About 24 of 64 CPUs were busy, and 886 starts waited for the memory budget, although all workers together held at most 12.5 GiB of the 72 GiB allowed. *Reading:* the estimate for a start is far above what a worker now needs.

### W4, a list after the judgment: yes

`conflicts.judgment-1.json` and `.txt` exist, written 46 s after the judgment was read. They agree with the final list: 7,678 items, 1,357 roots, and the same item ids (0 only in one of the two).

## (d) The list

- `counts.py --summary --conflicts` in full: `analysis/counts.txt`.
- Every item by class and kind: `analysis/listing.md`. The largest:

| Items | Roots | Label / class / kind |
|---|---|---|
| 2,214 | 2 | gap / spelling / `sema_undeclared_var_use` |
| 1,368 | 376 | gap / spelling / `parse_expected_namespace_name` |
| 1,113 | 0 | gap / spelling / `sema_member_def_no_match` |
| 886 | 0 | gap / spelling / `sema_unknown_typename` |
| 557 | 557 | gap / spelling / `place_read_two_ways` |
| 397 | 397 | gap / proof / `Changed` |
| 2 | 2 | conflict / collision/declaration |

**`digest_unknown_reasons`, in full:** `image: UnitHasErrors`, 1,054 readers; `source: the front end refuses the move of the plan: DestinationCollision OneEntity(ClassOrEnum)`, `clang::SourceMgr` and `llvm::SourceMgr`, 1 reader.

**Refused readers, 23:**

| Readers | Reason |
|---|---|
| 20 | `undecided`: a row that differs has no known place, `bindings in alias llvm::detail::check_has_free_function_rbegin<...>`, `place/incomplete (UnsweptSpecReplay)` |
| 2 | `undecided`: `llvm::bitfields_details::Impl::Mask`, `place/variable` (`CGLoopInfo.cpp`, `PatternInit.cpp`) |
| 1 | the digest is unknown, the first conflict below (`CommentParser.cpp`) |

By the tool's digest table, 187 of the 188 readers that parse have an equal digest. With 165 accepted, the 22 `undecided` ones are then held back although their digest is equal. That follows from the totals; I did not look it up reader by reader.

**The two conflicts** (in full in `analysis/conflicts.md`):

1. `clang::SourceMgr` and `llvm::SourceMgr`, 1 reader. `AST/CommentSema.h:26` declares `class SourceMgr;` in `clang`; the class of `llvm` has that name.
2. `clang::DomTreeNode` and `llvm::DomTreeNode`, 0 readers, `ownership_merge`. `Analysis/Analyses/Dominators.h:38` has an alias with that name.

**The stayer:** `clang::dataflow::test::SolverTest`, a pin from `SolverTest.h:17`, `stay_not_honoured`. Of the third pass's stayers only this one is left; `UncheckedOptionalAccessModel.cpp:38` is now written.

**The ten renamed names: expected none, found nine.** No conflict names them. `Value_clang` is in no item. Eight (`StringLiteral`, `ArrayType`, `FunctionType`, `PointerType`, `VectorType`, `BinaryOperator`, `UnaryOperator`, `ConstantExpr`, each with `_clang`) have one `place_read_two_ways` root each, in `NodeNames.h`, a header of the renames, and later errors after it. `Type_clang` is only in four later errors. Each item in full: `analysis/fourth.md`, part 5, and `analysis/renamed.md`. `steps.proposed` has 277 lines, 8 of them with a renamed name (`stay clang::StringLiteral_clang` and the same for the other seven).

### The 25 roots that block most readers

Each has one item in full with its source lines in `analysis/fourth.md`, part 6. Every cause is a reading.

| # | Readers | Place | Cause |
|---|---|---|---|
| 1 | 319 | `StaticAnalyzer/Core/Analyses.def:70` | W1's remainder: an enumerator is declared with a qualified name |
| 2 | 270 | `Frontend/CommandLineSourceLoc.h:126` | W2's remainder: a kept `using namespace clang;` in a function body |
| 3 | 167 | `StaticAnalyzer/Core/Analyses.def:29` | as 1, a function is declared with a qualified name |
| 4 | 160 | `AST/RecursiveASTVisitor.h:631` | `::clang::detail::isSameMethod` in a macro body keeps its text |
| 5 | 142 | `Sema/SemaConcept.h:277` | `clang::subsumes`, a call in a template, keeps its text |
| 6 | 117 | `ASTMatchers/ASTMatchersMacros.h:234` | `::clang::ast_matchers::...` in a macro body keeps its text |
| 7 | 78 | `lib/CodeGen/CGBuilder.h:251` | `uint64_t * CharUnits` used the global `operator*` of `CharUnits.h:225`; after the move an `operator*` in `llvm` hides it, and the argument's namespace no longer leads to it |
| 8 to 11 | 22 each | `llvm/Support/ErrorOr.h:237`, `:242`, `:233`, `:230` | a record of an unowned template of `llvm` differs; the same 22 `undecided` readers |
| 12 to 17 | 22 each | `llvm/ADT/MapVector.h:163`, `:214`, `:196`, `:169`, `:175`, `:114` | as 8 |
| 18 to 24 | 22 each | `llvm/ADT/StringMap.h:273`, `:418`, `:424`, `:255`, `:303`, `:285`, `:454` | as 8 |
| 25 | 22 | `llvm/ADT/StringSet.h:55` | as 8 |

An item also counts readers whose first error is another one, so these numbers are higher than the next table's.

### Images that do not parse: 1,054, by first error

There are only 8 different texts.

| Images | First error | Most frequent place (images) |
|---|---|---|
| 522 | expected namespace name | `CommandLineSourceLoc.h:126` (132) |
| 222 | no member named 'clang' in the global namespace | `RecursiveASTVisitor.h:631` (118), `ASTMatchersMacros.h:234` (104) |
| 134 | expected identifier | `Analyses.def:70` (134) |
| 93 | use of undeclared identifier 'clang' | `SemaConcept.h:277` (92) |
| 78 | invalid operands to binary expression (`uint64_t` and `CharUnits`) | `CGBuilder.h:251` (78) |
| 3 | out-of-line declaration of `createHTMLDiagnosticConsumer` does not match any declaration in namespace `llvm::ento` | `Analyses.def:29` (3) |
| 1 | no matching function for call to `abs` | `lib/AST/CommentSema.cpp:1018`; *reading:* `llvm::abs` of `APFloat.h` hides the global one |
| 1 | reference to `MacroDefinitionRecord` is ambiguous | `lib/ExtractAPI/API.cpp:148`; *reading:* `clang` and `clang::extractapi` each have a class of that name |

One example each, with the line of the source and of the image: `analysis/fourth.md`, part 7.

**`clang::subsumes` at `SemaConcept.h:277`:** one item, `sema_undeclared_var_use`, a root, 142 readers, first error of 92 images (349 images in the third pass). The tried text is `clang::subsumes`. In full in `analysis/fourth.md`, part 8.

## (e) If there is no final list

Does not apply. No stack samples were taken: the log was never silent for long.

## (f) Time and memory by step

"Old run" is the third pass.

| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 648 | 1,242 | 31.5 | 2.7 | 64 | 33 | 0.0 | 659 | 32.4 | 34 | 0.98 |
| survey, read | 10.8 | 56 | 1,242 | - | - | - | 647 | 11.0 | 56 | - | 650 | 1.00 |
| survey, placements: discover | 11.8 | 169 | 1,242 | 8.3 | 2.7 | 64 | 958 | 11.9 | 171 | 8.4 | 960 | 0.99 |
| survey, placements: check | 14.6 | 165 | 1,242 | 8.1 | 2.8 | 64 | 1054 | 14.8 | 167 | 8.2 | 1056 | 0.99 |
| survey, placements: rediscover | 17.3 | 27 | 176 | 7.1 | 2.2 | 64 | 1062 | 17.6 | 28 | 7.2 | 1064 | 0.96 |
| survey, with placements | 17.8 | 552 | 1,242 | 26.7 | 2.7 | 64 | 1067 | 18.0 | 562 | 27.2 | 1069 | 0.98 |
| fold 1 | 27.0 | 23 | 1,242 | - | - | - | 1306 | 27.4 | 23 | - | 1302 | 1.00 |
| plan, placements: discover | 27.4 | 234 | 1,242 | 11.6 | 2.9 | 64 | 1306 | 27.8 | 242 | 12.0 | 1302 | 0.97 |
| plan 1 | 31.3 | 649 | 1,242 | 31.9 | 2.9 | 64 | 1319 | 31.8 | 670 | 33.1 | 1319 | 0.97 |
| plan 1, read | 42.1 | 37 | 1,242 | - | - | - | 3053 | 43.0 | 36 | - | 2992 | 1.03 |
| reduce 1 | 42.7 | 37 | 1,242 | - | - | - | 4215 | 43.6 | 37 | - | 4225 | 0.99 |
| plain map | 43.3 | 390 | 1,242 | 17.4 | 3.2 | 63 | 3983 | 44.2 | 400 | 17.9 | 3913 | 0.97 |
| plain map, read 1 | 49.8 | 2 | 1,242 | - | - | - | 4204 | 50.9 | 2 | - | 4174 | 1.10 |
| fold 2 | 49.9 | 23 | 1,242 | - | - | 64 | 4086 | 50.9 | 24 | - | 3961 | 0.97 |
| plan, placements: discover | 50.2 | 235 | 1,242 | 11.6 | 2.8 | 64 | 3968 | 51.3 | 244 | 12.1 | 3652 | 0.96 |
| plan, placements: check | 54.1 | 148 | 1,242 | 7.3 | 2.7 | 64 | 3844 | 55.4 | 150 | 7.4 | 3652 | 0.98 |
| plan 2 | 56.6 | 666 | 1,242 | 32.1 | 3.0 | 64 | 3785 | 57.9 | 685 | 33.2 | 3652 | 0.97 |
| plan 2, read | 67.7 | 37 | 1,242 | - | - | - | 5547 | 69.3 | 36 | - | 5424 | 1.03 |
| reduce 2 | 68.3 | 38 | 1,242 | - | - | - | 6032 | 69.9 | 38 | - | 5901 | 0.99 |
| plain map, read 2 | 69.0 | 4 | 1,242 | - | - | - | 5875 | 70.5 | 4 | - | 5510 | 0.93 |
| definition sets, re-read 1 | 69.0 | 12 | 1 | 11.5 | 1.0 | 1 | 5875 | 70.6 | 17 | 11.3 | 5510 | 0.68 |
| image 1 | 69.2 | 432 | 175,990 | - | - | - | 9616 | 70.9 | 434 | - | 9296 | 1.00 |
| judgment 1 | 76.4 | 729 | 1,242 | 14.0 | 5.4 | 31 | 9617 | 78.1 | 1562 | 22.7 | 9297 | 0.47 |
| judgment 1, read | 88.6 | 45 | 1,242 | - | - | - | 11078 | 104.2 | 44 | - | 10986 | 1.02 |
| compiled comparison 1 | 89.3 | 46 | 0 | - | - | - | 9764 | 104.9 | 34 | - | 13338 | 1.37 |
| list 1 | 90.1 | 41 | - | - | - | - | 9156 | - | - | - | - | - |
| publication | 90.8 | 13 | - | - | - | - | 6778 | - | - | - | - | - |
| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 64 | 42.1 | 42.1 | 43.0 | 1.4 | 1.5, 1.4, 1.4, 1.3, 1.3 | 0 |
| survey, read | 10.8 | 6 | 0.0 | 0.6 | 3.8 | 0.0 | - | 0 |
| survey, placements: discover | 11.8 | 17 | 14.5 | 15.2 | 16.4 | 0.7 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 16 | 13.7 | 14.6 | 15.9 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.3 | 3 | 10.7 | 11.7 | 12.9 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.8 | 55 | 45.3 | 46.4 | 47.3 | 1.5 | 1.5, 1.5, 1.5, 1.5, 1.4 | 0 |
| fold 1 | 27.0 | 2 | 0.0 | 1.2 | 4.5 | 0.0 | - | 0 |
| plan, placements: discover | 27.4 | 24 | 22.8 | 24.1 | 25.2 | 0.9 | 1.0, 0.9, 0.9, 0.9, 0.8 | 0 |
| plan 1 | 31.3 | 65 | 54.3 | 55.6 | 56.5 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 42.1 | 3 | 0.0 | 2.9 | 6.8 | 0.0 | - | 0 |
| reduce 1 | 42.7 | 4 | 0.0 | 4.1 | 7.5 | 0.0 | - | 0 |
| plain map | 43.3 | 39 | 22.9 | 27.0 | 28.6 | 1.1 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| fold 2 | 49.9 | 3 | 4.8 | 8.7 | 10.2 | 0.1 | - | 0 |
| plan, placements: discover | 50.2 | 24 | 24.6 | 28.6 | 29.8 | 1.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | 0 |
| plan, placements: check | 54.1 | 15 | 12.2 | 16.1 | 17.6 | 0.5 | 0.5, 0.5, 0.4, 0.4, 0.4 | 0 |
| plan 2 | 56.6 | 66 | 56.6 | 60.4 | 61.3 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 2, read | 67.7 | 4 | 0.0 | 5.4 | 9.8 | 0.0 | - | 0 |
| reduce 2 | 68.3 | 4 | 0.0 | 5.9 | 9.7 | 0.0 | - | 0 |
| definition sets, re-read 1 | 69.0 | 1 | 0.3 | 6.1 | 9.8 | 0.3 | 0.5 | 0 |
| image 1 | 69.2 | 43 | 0.0 | 10.9 | 14.7 | 0.0 | - | 0 |
| judgment 1 | 76.4 | 73 | 11.4 | 20.8 | 24.0 | 2.0 | 2.0, 1.9, 1.6, 1.6, 1.5 | 0 |
| judgment 1, read | 88.6 | 5 | 0.0 | 10.8 | 15.0 | 0.0 | - | 0 |
| compiled comparison 1 | 89.3 | 4 | 0.0 | 11.8 | 16.0 | 0.0 | - | 0 |
| list 1 | 90.1 | 4 | 0.0 | 9.5 | 41.6 | 0.0 | - | 0 |
| publication | 90.8 | 2 | 0.0 | 8.9 | 46.5 | 0.0 | - | 0 |
| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| plan, placements: discover | 27.4 | 43 | 15 | 62 to 63 |
| plain map | 43.3 | 850 | 358 | 50 to 63 |
| judgment 1 | 76.4 | 886 | 700 | 18 to 33 |

- **Steps the top process does alone: 836 s = 13.9 minutes.** The largest is `image 1`, 432 s, as slow as before.
- **Units started again: 0** (third pass: 93).
- **Memory never passed 100 GiB.** The highest sample of all processes was 60.4 GiB, in plan 2; the container's 61.3 GiB. No process was killed for memory.
- At the end no `slip` process was left and every job slot was back.
- Other load: a four-unit trial (at most 4 workers, until about minute 10) and a one-unit trial of `slip rename` ran during the survey.

## The extra check: `slip rename` on the tree without renames

The pass ended at minute 105 of the work, so this was run: `clang::TargetOptions` to `TargetOptions_clang` with `--patch`, a new store, all of clang.

**No reader is refused any more (0, then 22). The run still ends with exit 1, for a reason that lies in the tree.**

| | Before (`wide/renames`) | Now |
|---|---|---|
| Readers not accepted | 22 | **0** |
| Readers decided by the rule for fresh names | 545 | 567 |
| Readers unchanged | 675 | 673 |
| Units that do not parse in the tree given | 0 | 2 |
| Exit, state | 1, `not_verified` | 1, `not_verified` (run reason `partial`) |
| Edits, files | 217, 69 | 217, 69 |
| Wall, minutes | 35.7 | 33.7 |

- The two units are `ClangFuzzer.cpp` and `ClangObjectiveCFuzzer.cpp` in `tools/clang-fuzzer`: `unknown type name 'uint8_t'`. The earlier run had the small patch `00-handle_cxx-cstdint.patch` below it, which cures them; this tree has no patch at all.
- `partial` is the only reason the run gives, and `--patch` wrote nothing because of it. *Reading:* with that patch the state would be an accepted one. It was not run.
- The message on the error output, `mismatch 567`, counts the accepted readers too. It reads like 567 refusals.
- The run's own lines: `analysis/rename.txt`.

## (g) What was not measured

- **What a second judgment would reach.** The list names what blocks one judgment, not what is left after the search goes on.
- **The errors behind the first one** of an image are seen only as later errors. A cure of the roots above can show new ones.
- **The readings of causes.** None was tested with a changed tool.
- **The same run again.** No figure has a spread.
- **Which of the eighteen renames or tool changes** made which difference to the third pass.
- **The rename check on a tree in which all units parse.**
- The moved tree was not built, and the list was not resolved.

## Files

`run.sh` with `steps` started the run, `collect.sh` made `analysis/`, `fourth.py` made its largest part, `rename-check.sh` is the extra check. `third-steps.md` has the third pass's steps in the form that `wide/rerun/steps.py` reads. The full lists (18 MB) are too large for the branch.
