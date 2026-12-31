section clang-analysis, 305 units (0 left out: did not parse), 64 CPUs: first judgment reached y at minute 42; ended by itself y (exit 1, stop conflicts), judgments 3; list y: 334 items, conflicts 0, gaps 334, blocked readers 76 of 305, accepted 229; top process peak 3.6 GiB; all processes peak 81.3 GiB

# Two sections of the wide stand-in, to their lists

The first section ended by itself before minute 100, so a second one, `clang-ast-sema`, was run the same way. Its part is at the end, "The second section".

| | `clang-analysis` | `clang-ast-sema` |
|---|---|---|
| Units | 305 | 308 (1 more did not parse) |
| First judgment ended at minute | 42 | 17 |
| Whole pass, minutes | 89.8 | 20.7 |
| Judgments; why the search ended | 3; the budget | 2; nothing more to propose |
| Readers accepted | 229 | 51 |
| Readers refused / not parsed | 61 / 15 | 1 / 256 |
| Items; roots | 334; 207 | 12,024; 8 |
| Top process peak, GiB | 3.6 | 11.3 |

# The first section: `clang-analysis`

**Yes: one whole section now reaches its first judgment and writes its list.** The pass took 89.8 minutes on 64 CPUs. The first judgment began at minute 23 and ended at minute 42, after two plan rounds. Nothing was published. All 334 items are labelled `gap`; there is no `conflict` and no plan gap.

**All 76 blocked readers have the same formal reason: the front end's digest of the unit is unknown.** The tool's summary (`digest_unknown_reasons`) splits them without overlap:

| Readers | Why the digest is unknown |
|---|---|
| 60 | `source: the front end refuses the move of the plan: StayInUnnamedNamespace` |
| 15 | `image: UnitHasErrors`: the image of the unit does not parse |
| 1 | `source: ... DestinationCollision Clash: clang::format and llvm::format` |

So most of the 190 `proof` items are differences that the records show in those readers, not separate reasons. No reader was refused because its digest differs (`digest_table`: `different` is 0 in every row).

Minutes are counted from the start of the pass (`slip migrate run`); the survey by `slip parse` before it took 1.9 minutes.

## Labels

x86_64 (AMD EPYC 9555P, 64 CPUs), container of 109 GiB; LLVM and clang 19.1.7 with `three-headers.patch`; `-std=gnu++23`; GCC 13, the front end reads libstdc++ 13 (`front_end_reads<13, 20250514>`); clang level 22 (no command names another); `clang` -> `llvm`, destination **full**; closed world over the section, which makes it a discovery run and no proof that the tree builds.

- Tool: `8c7e7c25cff38d670e1305ee0da43c609f01e774`, front end `58f15ae50cba7a6a2ea77d9627c485bd3b71878d`, profile `release`. It was not in `main` when it was built.
- Kit: `probes/onboarding` at `bb6581d3db29aaecc01b956ed38220c8ec0582bb`. Stand-in: `probes/wide-llvm` at `b87bf18484972f8402a1591ba3d443f49af5b8fd`.
- Command: `wide/run-section-80g.sh`, which is `wide/run-section.sh` with two changes: `--memory 80G` for `--memory 9G`, and `--judge-rounds 3` added. No `-j`; the tool used up to 64 workers.
- Set-up: build of the tool 3.8 minutes, stand-in 4.2 minutes. All 305 units of the section parsed.
- Small read-only scripts ran beside the tool in the last minutes of the first section and during the second.
- After both runs no process of the tool was left, and the job slots of the machine showed `over` 0 and `lost` 0.

## (b) Every step

CPU seconds are for one unit, over the finished units. `150` is the run in `wide/REPORT.md` (first 150 units of this section, 8 CPUs, tool `0ef546038229`); `1,224` is the run in `wide/full/REPORT.md` of `probes/wide-full` (all of clang, 64 CPUs, tool `3b622cbc1620` and four more changes). The 1,224 are other units with all of clang owned, so that column compares only roughly.

| Step | From minute | Wall, s | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | 150: wall, s; CPU s a unit; MiB | 1,224: wall, s; CPU s a unit; MiB |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 196 | 36.1 | 2.1 | 64 | 21 | 561; 29.1; 16 | 644; 32.2; 27 |
| survey placements: discover | 3.4 | 56 | 10.1 | 2.2 | 64 | 238 | all three: 315; 16.0; 164 | 168; 8.4; 696 |
| survey placements: check | 4.3 | 50 | 9.2 | 2.2 | 64 | 239 | | 164; 8.2; 841 |
| survey placements: rediscover (2 units) | 5.2 | 5 | 5.2 | 1.0 | 2 | 239 | | 26; 7.1; 4,162 |
| survey with placements | 5.3 | 156 | 28.6 | 2.1 | 64 | 285 | 592; 30.6; 164 | 2,407; 107.8; 4,168 |
| plan 1 placements: discover | 8.0 | 73 | 13.7 | 2.0 | 64 | 742 | 960; 49.5; 608 | 3,034; 78.5; 8,571 |
| plan 1 placements: check | 9.2 | 50 | 9.4 | 2.2 | 64 | 742 | 199; 8.1; 608 | 162; 8.1; 9,159 |
| plan 1 placements: rediscover (7 units) | 10.1 | 8 | 5.2 | 1.6 | 7 | 742 | with the check | 1,920; 35.7; 9,400 |
| **plan 1** | 10.2 | 171 | **31.7** | 2.0 | 64 | 743 | 3,474; **179.2**; 608 | cut at 783; 135.6 (first 205 units); 9,431 |
| map of the unedited tree | 13.5 | 128 | 23.8 | 2.2 | 64 | 1,065 | 376; 19.2; 1,641 | not reached |
| plan 2 placements: discover | 15.8 | 75 | 13.7 | 2.0 | 64 | 1,189 | 748; 37.1; 1,716 | not reached |
| plan 2 placements: check, rediscover (7 units) | 17.0 | 50, 9 | 9.4, 5.2 | 2.2, 1.7 | 64, 7 | 1,189 | cut | not reached |
| plan 2 | 18.0 | 172 | 31.6 | 2.2 | 64 | 1,189 | not reached | not reached |
| **judgment 1** | 23.0 | 1,129 | 76.7 | 2.2 | 64 | 1,500 | not reached | not reached |
| judgment 2 | 42.9 | 630 | 73.1 | 2.5 | 48 | 2,233 | not reached | not reached |
| judgment 3 | 76.9 | 667 | 69.4 | 2.2 | 40 | 3,056 | not reached | not reached |
| list | 88.6 | 68 | | | | 3,395 | | |

The plan step costs 5.7 times less CPU a unit than in the 150-unit run and its placement discovery 3.6 times less; the surveys cost about the same. The whole pass used 38.2 hours of CPU, 40 % of what 64 CPUs could give in that time.

The steps the top process does alone, summed over the pass (`analysis/run-times.txt` has all):

| Step | Times | Wall, s |
|---|---|---|
| definition sets, re-read (2 workers) | 78 | 920 |
| reduce | 79 | 462 |
| image | 78 | 167 |
| judgment, read | 3 | 75 |
| list | 1 | 68 |
| fold | 2 | 16 |
| plan, read | 2 | 15 |

**Two plan rounds ran before the first judgment.** Fold 1 had 2,155 movers and 130 stayers, fold 2 had 2,152 and 133. The three new stays are `S6` pins made after plan 1: `clang::dataflow::UncheckedOptionalAccessDiagnoser` and `clang::dataflow::UncheckedOptionalAccessModel` (the two of the 150-unit run) and `clang::dataflow::test::SolverTest`. For these three names all 305 units were planned again, 5.1 minutes from the start of the discovery to the end of plan 2. The census gives the holds as `unwritten_opening:unkeyed_unit` (the first two) and `unwritten_opening:stay_not_honoured`. There was no third plan round.

### 23 minutes between judgment 2 and judgment 3 with nearly all CPUs idle

After judgment 2 the tool made 75 images one after the other, for 1,385 s, before judgment 3 began. Each took about 18 s: `reduce` 5.6 s, a re-read of definition sets 11.8 s, the image 1.0 s. The re-read parsed 2 units each time for the same count of 69 sites.

No step ended for 20 minutes by the watcher's count, so two stack samples of the top process were taken at minute 75, 15 s apart, and the run was left to go on. `eu-stack` and `gdb` are not on the machine; `perf record -p` was used.

- Sample 1: the top process waits for its two workers in `slip_exec::pool::run_with`, called by `reread::run`, `Offers::recheck_definitions`, `Engine::prepare_like`, `Engine::project`, and with inlined frames resolved `Search::charge` (`protocol/search.rs:468`), `Search::trial`, `Search::forward`.
- Sample 2: nearly all samples are in one of the two workers, parsing.

`charge` projects each edit of a refuted batch by itself, in sequence, to find which edit a reader's regression belongs to. So this time grows with the number of edits in the batch. The size of the batch is not in the log.

## (c) Memory admission

Budget 80 GiB for the workers together. Only judgment 1 met it.

| Step | Units | Starts | Units started again | Most starts of one unit | Worker minutes not completed | Largest sum of workers, GiB | Five largest workers, GiB |
|---|---|---|---|---|---|---|---|
| every step before the judgments | 305 or fewer | one each | 0 | 1 | 0 | 42.9 | 1.4, 1.3, 1.3, 1.3, 1.2 (plan 2) |
| judgment 1 | 305 | 354 | 35 | 4 | 22.8 | 80.1 | 2.9, 2.8, 2.6, 2.5, 2.5 |
| judgment 2 | 305 | 305 | 0 | 1 | 0 | 61.9 | 3.0, 2.8, 2.7, 2.6, 2.6 |
| judgment 3 | 305 | 305 | 0 | 1 | 0 | 52.9 | 3.0, 2.8, 2.7, 2.6, 2.6 |

`analysis/steps.md` has the row of every step. All 49 starts that did not complete ended `killed_memory`, by the tool's own budget; the container had no out-of-memory event.

**No step was down to one worker for more than two minutes.** Judgment 1 was down to one worker for 392 s in all; the five stretches of a minute or more:

| From minute | Seconds | Units that ran alone in it, one after the other |
|---|---|---|
| 25.9 | 66 | `BlockInCriticalSectionChecker.cpp`, `DataflowEnvironmentTest.cpp` |
| 29.8 | 91 | `ConversionChecker.cpp`, `VforkChecker.cpp`, `AnalyzerOptions.cpp` |
| 32.5 | 79 | `ClangExtDefMapGen.cpp`, `ChromiumCheckModelTest.cpp` |
| 36.6 | 66 | `BoolAssignmentChecker.cpp`, `PointerIterationChecker.cpp` |
| 38.9 | 73 | `DebugSupportTest.cpp` |

From the log's job lines (`narrow.py`), and the same in worker counts sampled every 10 s. `samples.tsv` has one sample a minute, too few for this. Judgment 1 took 1.8 times as long as judgment 2 for 5 % more CPU.

## (d) The slowest units

No unit stands out: in every step over all units the slowest took 2.0 to 2.5 times the mean. The ten slowest of each step are in `analysis/steps.md`. The slowest of the main steps:

- **survey** (mean 36.1 s, slowest / mean 2.1): `TransferTest.cpp` 74 s, `TypeErasedDataflowAnalysisTest.cpp` 69 s, `MultiVarConstantPropagationTest.cpp` 64 s, `FalsePositiveRefutationBRVisitorTest.cpp` 61 s, `SingleVarConstantPropagationTest.cpp` 61 s, `CallDescriptionTest.cpp` 60 s, `DataflowEnvironmentTest.cpp` 60 s, `BugReportInterestingnessTest.cpp` 59 s, `StoreTest.cpp` 59 s, `UncheckedOptionalAccessModelTest.cpp` 58 s
- **plan 1** (mean 31.7 s, slowest / mean 2.0): `TransferTest.cpp` 65 s, `TypeErasedDataflowAnalysisTest.cpp` 56 s, `BugReportInterestingnessTest.cpp` 54 s, `MultiVarConstantPropagationTest.cpp` 54 s, `CallDescriptionTest.cpp` 53 s, `DataflowEnvironmentTest.cpp` 52 s, `SingleVarConstantPropagationTest.cpp` 51 s, `StoreTest.cpp` 51 s, `LoggerTest.cpp` 51 s, `FalsePositiveRefutationBRVisitorTest.cpp` 50 s
- **judgment 1** (mean 76.7 s, slowest / mean 2.2): `TransferTest.cpp` 168 s, `TypeErasedDataflowAnalysisTest.cpp` 153 s, `SignAnalysisTest.cpp` 143 s, `BugReportInterestingnessTest.cpp` 143 s, `TestingSupportTest.cpp` 142 s, `FalsePositiveRefutationBRVisitorTest.cpp` 142 s, `StoreTest.cpp` 141 s, `SimplifyConstraintsTest.cpp` 140 s, `RecordOpsTest.cpp` 139 s, `SValTest.cpp` 138 s

## (e) The list

`counts.py --summary --conflicts` in full: `analysis/counts.txt`. The items: `analysis/list.md` (all causes, and one item in full for each of the 10 most frequent and the 10 that block most readers, with the source lines).

| | Items | Roots |
|---|---|---|
| all | 334 | 207 |
| `conflict` | 0 | 0 |
| `gap` | 334 | 207 |
| class `proof` | 190 | 190 |
| class `spelling` | 144 | 17 |
| class `plan` (plan gaps) | 0 | 0 |

**Readers:** 305 in all, 229 accepted, 61 refused, 15 not parsed, 0 without a verdict. With `--judge-rounds 3` the search ended on its budget (`forward_stop budget`), so a run with the default of 40 could have a shorter list.

**What each judgment changed** (the records alone, before the digest is asked; `analysis/judgments.txt`):

| Judgment | Accepted by the records | Rejected by the records | Not parsed |
|---|---|---|---|
| 1 | 2 | 243 | 60 |
| 2 | 3 | 284 | 18 |
| 3 | 3 | 287 | 15 |

The two repairs brought 45 readers to parse. The records alone accept almost no reader: every rejected one has unresolved `satisfaction` rows. The 229 accepted readers of the list are accepted because their digests are equal.

**By kind:** `sema_undeclared_var_use` 97, `Changed` 77, `Added` 44, `Removed` 42, `sema_unknown_typename` 18, `DerivedIndeterminate` 15, `sema_unexpected_typedef_ident` 10, `parse_expected_expression` 9, `DerivedChanged` 8, and 14 in ten more kinds (`counts.py` prints four of the kinds as `other`).

**The spelling items are few causes.** 92 of the 144 are in one reader, `clang/lib/StaticAnalyzer/Core/CheckerHelpers.cpp`: 1 root, `use of undeclared identifier 'BO_PtrMemD'` at `clang/include/clang/AST/OperationKinds.def:376`, and 91 later errors after it. The 17 roots:

| Roots | What |
|---|---|
| 9 | `unknown type name 'CheckerManager'`, each in one checker source where a macro writes the declaration, as `void ento::register##name(CheckerManager &mgr)` at `CStringChecker.cpp:2845` |
| 3 | `use of undeclared identifier`: `BO_PtrMemD`; `notInSafeBufferOptOut` (`UnsafeBufferUsage.cpp:1449`); `SolverTest` (`WatchedLiteralsSolverTest.cpp:22`, one of the three pinned names) |
| 1 | `reference to 'ento' is ambiguous` (`SarifDiagnostics.cpp:53`, tried `ento::createSarifDiagnosticConsumer`) |
| 1 | `expected namespace name` (`ClangExtDefMapGen.cpp:33`, tried `clang::cross_tu`) |
| 1 | `expected class name` (`ExprEngineVisitTest.cpp:32`, tried `Checker`) |
| 2 | `opening_not_written`: `UncheckedOptionalAccessModel.cpp:38` (`unkeyed_unit`) and `SolverTest.h:17` (`stay_not_honoured`); they block no reader by themselves |

**The 15 most frequent root causes.** The file names only the first five readers of an item, so the number of different readers of a cause lies between the two reader columns.

| Items | Most readers of one item | Readers, summed | What |
|---|---|---|---|
| 20 | 1 | 20 | gap / proof / Removed / Removed: <using_directive clang> |
| 19 | 2 | 20 | gap / proof / Added / Added: <using_directive clang (the part the rule leaves)> |
| 14 | 1 | 14 | gap / proof / Removed / Removed: <using_directive clang::ento> |
| 9 | 1 | 9 | gap / spelling / sema_unknown_typename / unknown type name … |
| 8 | 1 | 8 | gap / proof / Added / Added: <using_directive clang::ento (the part the rule moves)> |
| 7 | 1 | 7 | gap / proof / Added / Added: (anonymous namespace)::<using_directive clang (the part the rule leaves)> |
| 7 | 1 | 7 | gap / proof / Removed / Removed: (anonymous namespace)::<using_directive clang> |
| 6 | 1 | 6 | gap / proof / Added / Added: <using_directive clang::ento (the part the rule leaves)> |
| 4 | 1 | 4 | gap / proof / DerivedIndeterminate / DerivedIndeterminate: bindings in deduction of template <class, class> typename enable_if<!std::is_reference_v<OStream> && std::is_base_of_v<raw_ostream, OStream>, type-parameter-0-0 &&>::type llvm::operator<<(type-param |
| 3 | 1 | 3 | gap / spelling / sema_undeclared_var_use / use of undeclared identifier … |
| 1 | 39 | 39 | gap / proof / digest_unknown / the outcome digest is unknown: source: the front end refuses the move of the plan: StayInUnnamedNamespace |
| 1 | 23 | 23 | gap / proof / Changed / Changed: template <class> void clang::ento::CheckerManager::_registerListenerForEvent(clang::ento::CheckerFn<void (const void *)>) |
| 1 | 23 | 23 | gap / proof / Changed / Changed: template <class> void clang::ento::CheckerManager::_registerDispatcherForEvent() |
| 1 | 23 | 23 | gap / proof / Changed / Changed: template <class> void clang::ento::CheckerManager::_dispatchEvent(const type-parameter-0-0 &) const |
| 1 | 20 | 20 | gap / proof / Changed / Changed: clang::dataflow::ASTMatchSwitchBuilder::Build() && |

The causes after the tenth have one item each, so their order there is by readers.

**The roots that block most readers:**

| Readers of the item | Items | What |
|---|---|---|
| 39 | 1 | gap / proof / digest_unknown / the outcome digest is unknown: source: the front end refuses the move of the plan: StayInUnnamedNamespace |
| 23 | 1 | gap / proof / Changed / Changed: template <class> void clang::ento::CheckerManager::_registerListenerForEvent(clang::ento::CheckerFn<void (const void *)>) |
| 23 | 1 | gap / proof / Changed / Changed: template <class> void clang::ento::CheckerManager::_registerDispatcherForEvent() |
| 23 | 1 | gap / proof / Changed / Changed: template <class> void clang::ento::CheckerManager::_dispatchEvent(const type-parameter-0-0 &) const |
| 20 | 1 | gap / proof / Changed / Changed: clang::dataflow::ASTMatchSwitchBuilder::Build() && |
| 18 | 1 | gap / proof / Changed / Changed: clang::dataflow::DataflowAnalysis::isEqualTypeErased(const clang::dataflow::TypeErasedLattice &, const clang::dataflow::TypeErasedLattice &) |
| 18 | 1 | gap / proof / Changed / Changed: clang::dataflow::DataflowAnalysis::widenInternal(clang::dataflow::DataflowAnalysis::Rank1, const type-parameter-0-1 &, const type-parameter-0-1 &) |
| 17 | 1 | gap / proof / Changed / Changed: template <class> llvm::Error clang::dataflow::test::checkDataflow(clang::dataflow::test::AnalysisInputs<type-parameter-0-0>, std::function<void (const clang::dataflow::test::AnalysisOutputs &)>) |
| 11 | 1 | gap / proof / Changed / Changed: clang::ento::checker_registry::FullNameLT::operator()(const type-parameter-0-0 &, const type-parameter-0-0 &) |
| 11 | 1 | gap / proof / Changed / Changed: template <class> void clang::ento::CheckerRegistry::addChecker(llvm::StringRef, llvm::StringRef, llvm::StringRef, bool) |
| 7 | 1 | gap / proof / Indeterminate / Indeterminate: <order> |
| 6 | 1 | gap / proof / Changed / Changed: clang::ento::CallDescriptionMap::lookup(const clang::ento::CallEvent &) const |
| 6 | 1 | gap / proof / Changed / Changed: clang::ento::CallDescriptionMap::lookupAsWritten(const clang::CallExpr &) const |
| 5 | 1 | gap / proof / DerivedIndeterminate / DerivedIndeterminate: <substitution unkeyed default_arg> |
| 5 | 1 | gap / proof / DerivedIndeterminate / DerivedIndeterminate: <substitution unkeyed alias> |

The first row is the front end's refusal itself. The item names no place and no entity, and the tool does not say which declaration it is. None of the 133 stayers in the summary has an unnamed namespace in its name.

**Plan gaps:** none. **Refused readers:** the 61 above, 60 for `StayInUnnamedNamespace` and 1 for the `format` collision by the table at the top.

**How much of the list comes from the cut.** The section owns the folders of `Analysis`, `CrossTU`, `Index` and `StaticAnalyzer`. `BO_PtrMemD` and the 91 errors after it come from an enumerator of `AST`, which this section does not own and which therefore stays in `clang`. That is one root and 92 items; one more root is in a header of `Sema`. The other roots with a place are in owned files (119) or in LLVM and third-party headers (75).

## (f)

Not needed: there is a list.

# The second section: `clang-ast-sema`

section clang-ast-sema, 309 units (1 left out: did not parse), 64 CPUs: first judgment reached y at minute 17; ended by itself y (exit 1, stop conflicts), judgments 2; list y: 12024 items, conflicts 0, gaps 12024, blocked readers 257 of 308, accepted 51; top process peak 11.3 GiB; all processes peak 58.7 GiB

Same commit, kit, command and labels, a new folder, `--stop-after 69`. It ended by itself after 20.7 minutes; no signal was sent. The unit left out is `clang/lib/AST/ParentMapContext.cpp`: `invalid application of 'sizeof' to an incomplete type 'clang::ParentMapContext::ParentMap'`, seen in `unique_ptr.h` of libstdc++ 13.

**The pass was short because the image does not parse, not because the section is easy.** 259 of 308 readers did not parse in judgment 1 and 256 in judgment 2. The search then had nothing to propose (`forward_stop nothing_to_propose`) and ended with one judgment left.

## Steps

| Step | From minute | Wall, s | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|
| survey | 0.0 | 153 | 27.4 | 2.9 | 64 | 21 |
| survey placements: discover | 2.7 | 41 | 7.5 | 2.9 | 64 | 237 |
| survey placements: check | 3.4 | 38 | 7.1 | 3.0 | 64 | 251 |
| survey placements: rediscover (68 units) | 4.1 | 11 | 4.7 | 2.3 | 64 | 254 |
| survey with placements | 4.2 | 126 | 23.0 | 3.1 | 64 | 288 |
| plan 1 placements: discover | 6.5 | 61 | 11.3 | 3.0 | 64 | 428 |
| plan 1 placements: check | 7.5 | 38 | 7.1 | 2.9 | 64 | 428 |
| plan 1 placements: rediscover (48 units) | 8.1 | 18 | 6.9 | 2.5 | 48 | 428 |
| plan 1 | 8.4 | 150 | 27.3 | 3.1 | 64 | 443 |
| map of the unedited tree | 12.1 | 92 | 15.5 | 3.4 | 64 | 1,470 |
| judgment 1 | 15.1 | 92 | 16.1 | 3.4 | 64 | 3,835 |
| judgment 2 | 18.1 | 100 | 13.9 | 3.6 | 49 | 7,407 |
| list | 20.1 | 23 | | | | 9,536 |

One plan round ran before the first judgment: fold 1 had 2,857 movers and 2,583 stayers (`S1` dependency 2,150, `PhysicalFriend` 421, `S7` 12), and no pin was made after it. The first image had 71,146 edits in 684 files and took 68 s. The three images took 82 s in all; there was no long run of them as in the first section.

**Memory.** The top process grew from 1.4 GiB after the map to 11.3 GiB at its peak, three times the first section. No unit was started twice, every worker completed, the largest sum of workers was 64.9 GiB by the tool and the largest worker 1.9 GiB. No step was down to one worker for more than 4 s. `summary.json` is 941 MB (267 MB in the first section) and `round-1.json` 833 MB; they stay on the machine.

## Slowest units

- **survey** (mean 27.4 s, slowest / mean 2.9): `ASTImporterTest.cpp` 79 s, `SemaExpr.cpp` 77 s, `SemaExprCXX.cpp` 73 s, `SemaOpenMP.cpp` 72 s, `SemaTemplate.cpp` 71 s, `SemaDeclCXX.cpp` 67 s, `SemaTemplateInstantiate.cpp` 66 s, `SemaDecl.cpp` 66 s, `SemaTemplateDeductionGuide.cpp` 65 s, `SemaTemplateDeduction.cpp` 65 s
- **plan 1** (mean 27.3 s, slowest / mean 3.1): `SemaExpr.cpp` 85 s, `ASTImporterTest.cpp` 81 s, `SemaTemplate.cpp` 76 s, `SemaExprCXX.cpp` 76 s, `SemaTemplateInstantiate.cpp` 73 s, `SemaTemplateDeduction.cpp` 73 s, `SemaDeclCXX.cpp` 72 s, `SemaDeclAttr.cpp` 72 s, `SemaOpenMP.cpp` 71 s, `SemaTemplateDeductionGuide.cpp` 70 s
- **judgment 1** (mean 16.1 s, slowest / mean 3.4): `SarifTest.cpp` 55 s, `CommentLexer.cpp` 45 s, `Sarif.cpp` 42 s, `FileManagerTest.cpp` 40 s, `SourceManager.cpp` 39 s, `Diagnostic.cpp` 38 s, `SourceLocation.cpp` 35 s, `CommentLexer.cpp` 35 s, `SemaDeclCXX.cpp` 32 s, `SemaExpr.cpp` 32 s
- **judgment 2** (mean 13.9 s, slowest / mean 3.6): `SarifTest.cpp` 49 s, `SourceManager.cpp` 38 s, `CommentLexer.cpp` 38 s, `FileManagerTest.cpp` 37 s, `Sarif.cpp` 36 s, `DarwinSDKInfoTest.cpp` 32 s, `Diagnostic.cpp` 31 s, `CommentTextTest.cpp` 31 s, `SourceLocation.cpp` 31 s, `SemaExpr.cpp` 30 s

## The list: 12,024 items from 8 roots

12,023 items are `spelling` and 1 is `proof`; all are `gap`, none `conflict`, and there is no plan gap. 12,016 of them are later errors. `ast-sema/counts.txt` is the output of `counts.py`; `ast-sema/list.md` has every root in full with its source.

| Readers of the root | Later errors after it | Root | Place |
|---|---|---|---|
| 219 | 5,239 | `cannot initialize a member subobject of type 'Bits' with an rvalue of type 'int'` | `clang/include/clang/AST/DependenceFlags.h:148` |
| 105 | 308 | `invalid operands to binary expression ('FloatModeKind' and 'FloatModeKind')` | `clang/include/clang/Basic/TargetInfo.h:979` |
| 75 | 1 | `unknown type name 'StringRef'` | `clang/include/clang/Lex/ModuleMap.h:66` |
| 74 | 0 | `unknown type name 'StringRef'` | `clang/include/clang/APINotes/APINotesManager.h:85` |
| 1 | 6,409 | `no member named 'NUM_BUILTIN_DRIVER_DIAGNOSTICS' in namespace 'clang::diag'` | `clang/lib/Basic/DiagnosticIDs.cpp:168` |
| 1 | 53 | `unknown type name 'StringRef'` | `clang/include/clang/CodeGen/ObjectFilePCHContainerOperations.h:19` |
| 1 | 6 | `reference to 'diag' is ambiguous` | `clang/unittests/Basic/DiagnosticTest.cpp:41` |
| 1 | 0 | `the outcome digest is unknown: ... StayInUnnamedNamespace` | none given; the reader is `clang/lib/AST/CommentCommandTraits.cpp` |

A reader can have more than one root, so the first column does not add up to 257.

What the summary and the source show about the roots, without a trial of any edit:

- **Enumerations stay while their operators move.** `clang::FloatModeKind` and `clang::TypeDependenceScope` are stayers (`S1` dependency). `clang::operator|` and `clang::operator&`, which `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` declares by `using ::llvm::BitmaskEnumDetail::operator|` and so on, are movers. By the source, the two roots with most readers are places where a staying enumeration needs such an operator in `clang`.
- **Three roots come from the cut.** `Lex`, `APINotes` and `CodeGen` are not owned by this section, so their headers stay in `clang`, while the using-declaration `clang::StringRef` (`clang/Basic/LLVM.h:73`) moves. A run that owns those folders may not have these roots.
- **More than half of the items are in one file.** 6,410 of 12,024 come from `DiagnosticIDs.cpp:168` and what follows it. The unnamed enumerations of `clang::diag` are divided: some move and some stay.

## (g) Not measured (both sections)

- Which declaration makes the front end say `StayInUnnamedNamespace`. Not looked for beyond the names of the stayers.
- What the list would be with more than 3 judgments, or if the 76 readers had a digest. More can be hidden behind an unknown digest.
- Whether any of the 229 accepted readers is right by a compiler: nothing was built or compared with one.
- The number of edits in the batch that the 23 minutes went through, and whether that time grows in proportion.
- A run with another `--memory`: whether more than 80 GiB would shorten judgment 1.
- The top process was not profiled apart from the two samples.
- Which readers of `clang-ast-sema` would be accepted if its 256 readers parsed; their real differences are not on the list.
- The readings marked "by the source" below: no edit was tried.
- Every figure is from one run.

## Files

`../run-section-80g.sh` (the run), `records.py` (steps, admission, slowest units), `narrow.py` (one-worker stretches), `list.py` (the list), `analysis/` and `ast-sema/` (outputs of the two sections). The stores, logs and samples stay on the machine.
