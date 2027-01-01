all of clang, twenty names renamed, 15 hand edits, tool main 19368c69db91 reviewed (front end 4e74e6cc8194), 1,242 units, 64 CPUs, one judgment: judgment y at minute 95.4 (began 49.7); ended by itself y (exit 1, stop `conflicts`); published n; list y: 230 items, 191 roots, conflicts 5, gaps 225 (spelling 40, proof 183, no verdict 2), items without a step 222; readers accepted 1,238, refused 1, image not parsed 1, no verdict 2; parsing units with an equal digest 1,234 of 1,241, the other 7 equal in the core; stayers 0 of 14,429; workers 47; peaks 11.0 GiB (top process) / 56.7 GiB (all processes, sampled)

Every figure is `tool main 19368c69db91, reviewed`, from ONE run. The 15 hand edits are not reviewed. What was done after the run has ended is marked **after the run**. A *reading* is what I conclude from code and counts. Places are relative to `clang`. The run had `--memory 88G` (sixth pass: 72G).

**Did it publish? No. 1,238 of 1,242 readers accept the image; four readers and one name clash are left.**

| What is left | Blocks | Cure |
|---|---|---|
| `TransferTest.cpp`: `Value` is ambiguous | 1 reader, 40 items | hand edit `hand/next/0016`, one line |
| `toAPValue.cpp`: `APSInt` finds the class and no longer its alias | 1 reader, 187 items | hand edit `hand/next/0017`, four places; more judgments should do it too |
| `clang::CallGraph` and `llvm::CallGraph` would be one class | the image, 1 item | the two renames in `hand/next/0018` |
| `Gnu.cpp` and `ParsedAttr.cpp`: no verdict | 2 readers, 2 items | none by hand: a defect of the front end, section (e) |

- **The two readers without a verdict would stop every run.** The cause is found: a judging job reads the source with one more recording option than the map, and that changes a type that the digest contains.
- **Beyond what the tool can see:** `clang::CallGraphNode` has a namesake in LLVM too, and both define `print() const`. No unit of clang reads LLVM's, so the tool says nothing. *Reading:* the moved clang would not link; a small program shows it (section (d), 3).
- **Of six older hand edits, 2, 9, 13 and 14 look needless with more judgments;** 10 and 15 stay (section "Five judgments without six hand edits").

## (b) Beside the sixth and the fifth pass

| | Fifth pass | Sixth pass | This pass |
|---|---|---|---|
| Readers judged | 1,242 | 938, and 304 after the stop | 1,242 |
| Readers accepted | 500 | not known: no list | 1,238 |
| Readers refused | 0 | not known: no list | 1 |
| Images not parsed | 742 | 16 of 938; 19 of 1,242 with those after the stop | 1 |
| Readers without a verdict | not in its report | 2, and the 304 | 2 |
| Parsing units with an equal digest | 500 of 500 | 917 of 922; 5 equal in the core; 0 different | 1,234 of 1,241; 7 equal in the core; 0 different |
| Stayers | 1 of 14,495 | 1 of 14,495 | 0 of 14,429 |
| Items | 6,723 | no list | 230 |
| Roots | 1,163 | no list | 191 |
| Edits `image 1` started from | not in its report | 13,276 | 6,036 |
| Changed lines of the image | 170,640 edits | not written out | 5,976 lines in 2,118 files (**after the run**, written over a copy) |
| Judgment, from minute to minute | 79.2 to 109.1 | 76.2 to the stop at 125.1 | 49.7 to 95.4 |
| The run, minutes | 110.5 | 125.1 (stopped) | 100.1 |
| Workers in the judgment, most | 34 | 24 | 47 |
| Peak of the top process, GiB | 12.6 | 11.9 | 11.0 |
| Peak of all processes, GiB, sampled | 55.7 | 52.7 | 56.7 |

The passes differ in source and tool: this one has five more hand edits than the sixth and a later `main`, and more memory.

## (c) Each cause of the sixth pass

| | Fifth pass | Sixth pass | This pass |
|---|---|---|---|
| Images that fail first at a directive | 624 | 14 | **0** |
| `using namespace clang;` kept | 660 of 928 | 10 of 928 | **0 of 927 that a unit reads** |
| `place_read_two_ways` items | 557 | no list | 0 |
| `stay_spreads` items | not in its report | no list | 0 |
| `stay_roots_total`, `stay_followers_total` | not in its report | no summary | 0 and 0 |
| `released_by_digest` readers and rows | not in its report | no summary | 563 readers, 47 rows |

Three more directives are in `lib/DirectoryWatcher` files for other systems, which no unit reads. They stay as they are. No directive is kept in a file that was read, so no record of one is left to explain.

| Cause of the sixth pass | Images then | Gone? | How |
|---|---|---|---|
| R1, a typed fixture stays | 10 | **y** | hand edit 12; nine of the ten images are accepted, and behind the tenth, `TransferTest.cpp`, was an ambiguous `Value` |
| R2, `ExprConstShared.h` keeps its directive | 5 | **y** | hand edit 11 |
| R3, `Value` is ambiguous in `ClangScanDeps.cpp`, `CXExtractAPI.cpp` | 2 | **y** | hand edit 14 |
| R4, `deref` is ambiguous in `StencilTest.cpp` | 1 | **y** | hand edit 15 |
| R5, `toString` is hidden in `SanitizerArgs.cpp` | 1 | **y** | hand edit 13 |
| R6, two readers without a verdict | 2 | **n** | the same two, with the same digests; see (e) |

## (d) The list

`counts.py --summary --conflicts` in full: `analysis/counts.txt`. Every item: `analysis/items.md`. One item of each cause in full: `analysis/items-in-full.txt`.

| Items | Roots | Label | Class / kind | Reader |
|---|---|---|---|---|
| 172 | 172 | gap | proof / `Changed` | `unittests/AST/Interp/toAPValue.cpp` |
| 40 | 1 | gap | spelling / `sema_ambiguous_reference` | `unittests/Analysis/FlowSensitive/TransferTest.cpp` |
| 7 | 7 | gap | proof / `DerivedIndeterminate` | `toAPValue.cpp` |
| 4 | 4 | conflict | collision/binding / `denotes_other` | `toAPValue.cpp` |
| 4 | 4 | gap | proof / `DerivedChanged` | `toAPValue.cpp` |
| 2 | 2 | gap | unattributed / `no_verdict` | `lib/Driver/ToolChains/Gnu.cpp`, `lib/Sema/ParsedAttr.cpp` |
| 1 | 1 | conflict | collision/declaration / `ownership_merge` | none: the image itself |

No root blocks more than one reader, so there is no order among them. The 191 roots have four causes, each below.

### 1. `Value` is ambiguous (one image that does not parse, 40 items)

`TransferTest.cpp:219` says `const Value *FooVal = Env.getValue(*FooLoc);`. Its first error, and the only text of all 40, is `reference to 'Value' is ambiguous`. The file's own namespace has three directives, for `clang`, `dataflow` and `test`. After the move the first is for `llvm`, so `Value` is `llvm::Value` and `llvm::dataflow::Value`.

- **New only to us:** in the sixth pass this image failed earlier, at a directive.
- **Hand edit (`hand/next/0016`):** `using dataflow::Value;` after the directives. **After the run** the unit parses with it, in the source and in a copy of the image.
- **Gap of the tool:** it has no spelling for the place (`tried: no spelling at this place`). `small/ambiguous-plain-name` shows it in three files, and there five judgments do not help either.

### 2. `APSInt` finds the class and not its alias (one refused reader, 187 items)

`toAPValue.cpp` has directives for `clang` and `clang::interp`, and says `APSInt I;` in lines 69, 85, 141 and 186. Before the move that is the alias `using APSInt = llvm::APSInt;` in `clang::interp`. After it the directive for `llvm` finds the class as well. Both are one type, so there is no error, and the outcome digest is equal.

- **Refused all the same:** the name is bound to another entity than before (`denotes_other`), and that stands over an equal digest.
- *Reading:* the other 183 items of this reader are not causes of their own. 334 other readers have rows of the same kinds and were accepted because their digest is equal. Here the four names keep the reader refused, and then all its rows are listed.
- **Hand edit (`hand/next/0017`):** `llvm::APSInt` at the four places. The unit parses, in the source and in a copy of the image (**after the run**).
- **More judgments may do it too:** `small/alias-beside-its-class` is refused with one judgment and published in the second, with the qualified name written. The step that the list offers, `stay clang::interp::APSInt`, is not needed.
- **Gap of the tool:** an alias and the class it names are counted as two meanings. An equal digest could settle that.

### 3. Two classes `CallGraph` (the image, 1 item)

`include/clang/Analysis/CallGraph.h:42` defines `clang::CallGraph`. `llvm/Analysis/GlobalsModRef.h`, which `lib/CodeGen/BackendUtil.cpp` reads, declares `llvm::CallGraph`. The move makes one class of two.

- **`rename` step:** `rename clang::CallGraph CallGraph_clang class`, as the list proposes.
- **That is not enough.** `CallGraphNode` beside it has a namesake in `llvm/Analysis/CallGraph.h:166`. Both define `print(raw_ostream &) const` and `dump() const` in a `.cpp` file. No unit of clang reads that header, so nothing can report it.
- **What happens then:** `small/clash-no-unit-sees` is published in one judgment, and the moved program does not link: `multiple definition of neu::Node::print() const`.
- **`hand/next/0018`** has both renames, made with `slip rename` (93 edits in 4 files; the three units that read them accept both). **After the run** the three units parse with them, in the source and in a copy of the image.
- **Gap of the tool:** it compares with what the units read, not with what the program is linked with.
- **Two more by a search of the text:** classes that a header of each side defines directly in its namespace are `CallGraph`, `CallGraphNode`, `Interpreter` and `LiveVariables`. The search saw 1,408 classes of clang and 3,409 of LLVM; it is a pattern over the headers and can miss some. Whether the last two break a link was not tried.

### 4. Two readers without a verdict

`lib/Driver/ToolChains/Gnu.cpp` and `lib/Sema/ParsedAttr.cpp`: section (e). No hand edit and no step helps.

### Units whose digest is not equal

None is different. Seven tests are equal in the core, in 14 rows, all with `spelled_text` only: googletest and `assert` put the text of an argument into a message, and the move changes that text. They are accepted.

| Unit | Functions, by line |
|---|---|
| `unittests/AST/AttrTest.cpp` | 171 |
| `unittests/AST/TypePrinterTest.cpp` | 174 |
| `unittests/ASTMatchers/ASTMatchersNodeTest.cpp` | 185 |
| `unittests/ASTMatchers/ASTMatchersNarrowingTest.cpp` | 424 |
| `unittests/Sema/ExternalSemaSourceTest.cpp` | 225, 237, 252, 271, 287, 303 |
| `unittests/Sema/GslOwnerPointerInference.cpp` | 16, 28, 40 |
| `unittests/StaticAnalyzer/ParamRegionTest.cpp` | 19 |

## (e) The readers without a verdict

**The cause:** a judging job reads the unchanged source with the front end's option `odr_uses` on, and the plain map reads it with the option off. With it the front end evaluates an expression earlier, and the type it then keeps for an array of three strings is `const char *[3]` instead of `const char *const[3]`. The digest contains that type.

| Reader | The one digest that differs | In the map | In the job |
|---|---|---|---|
| `lib/Driver/ToolChains/Gnu.cpp` | declared, of `lib/Driver/ToolChains/Gnu.h` (117 units) | `82b14fb4ff63` | `37c25f656f6a` |
| `lib/Sema/ParsedAttr.cpp` | derived, of `AttrParsedAttrImpl.inc` (2,524 units) | `84ea038e677c` | `7e39231ca6ac` |

**`ParsedAttr.cpp` has no verdict this time either.** The reason in both verdicts: `pre-image: its digests are not those of the map shard`. Both outcome digests are equal.

- **Does a reading outside the run give the odd values? Yes, both, and every time** (**after the run**, `twoways/`). Of the job's options only `odr_uses` does it. Each other one alone, and all others together, give the map's values.
- **What differs in the digest:** 1 of 117 units of `Gnu.h` (`CollectLibDirsAndTriples`, its arrays of three triples at `Gnu.cpp:2487`, `2546`, `2554`) and 10 of 2,524 of the `.inc` file (`XArgNames`). All ten are arrays of exactly three strings; the 153 `XArgNames` of other lengths are the same.
- **Where it comes from:** the front end keeps one entry for all arrays of one element type and length, without the `const` of the element, and remembers the first type it met (`kiln_oven/src/ty.rs:1141`). A value is then written with that type (`kiln_oven/src/value.rs:1588`).
- **Which comes first:** with `odr_uses` it is the `std::array<const char *, 3>` of a loop in a template's definition, evaluated by `decide_odr_pattern_vars` (seen in the call stacks). Without, it is the constant itself. *Reading:* the loop is `llvm/Support/FormatProviders.h:377`, the only one of that form in the headers.
- **Smallest program:** `small-array-type/m.cpp`, nine lines. The digest of `names` differs between the two readings.
- *Reading:* the sixth pass found a verdict for both when it judged them again, because `slip verify` does not set the option. It is neither chance nor the worker.

**Does a worker that has judged another reader first read otherwise? It cannot be the cause here:** each of the 1,242 readers had a process of its own.

| Reader | Process's readers before it | Start | Began at minute of the judgment |
|---|---|---|---|
| `Gnu.cpp` | none | first | 2.6 |
| `ParsedAttr.cpp` | none | first | 22.5 |
| ten readers with a verdict, at random | none, for each | first | `analysis/workers.md` |

## (f) Time and memory by step

| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Sixth: from minute | Sixth: wall, s | Sixth: CPU s a unit | Wall / sixth |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 644 | 31.8 | 64 | 33 | 0.0 | 646 | 31.8 | 1.00 |
| survey, read | 10.8 | 56 | - | 64 | 646 | 10.8 | 56 | - | 1.00 |
| survey, placements: discover | 11.7 | 172 | 8.5 | 64 | 958 | 11.7 | 171 | 8.4 | 1.01 |
| survey, placements: check | 14.6 | 167 | 8.2 | 64 | 1053 | 14.6 | 166 | 8.1 | 1.01 |
| survey, placements: rediscover | 17.3 | 27 | 7.2 | 64 | 1061 | 17.3 | 27 | 7.1 | 1.00 |
| survey, with placements | 17.8 | 552 | 26.8 | 64 | 1066 | 17.8 | 555 | 26.8 | 0.99 |
| fold 1 | 27.0 | 23 | - | - | 1304 | 27.1 | 23 | - | 1.00 |
| plan, placements: discover | 27.4 | 224 | 11.1 | 64 | 1304 | 27.4 | 224 | 11.0 | 1.00 |
| plan 1 | 31.1 | 630 | 31.1 | 64 | 1317 | 31.2 | 638 | 31.3 | 0.99 |
| plan 1, read | 41.6 | 36 | - | - | 2809 | 41.8 | 36 | - | 1.00 |
| reduce 1 | 42.2 | 35 | - | - | 4037 | 42.4 | 35 | - | 1.00 |
| plain map | 42.8 | 382 | 18.9 | 64 | 3913 | 43.0 | 399 | 17.8 | 0.96 |
| plain map, read 1 | 49.1 | 2 | - | - | 4139 | 49.6 | 2 | - | 1.00 |
| image 1 | 49.2 | 30 | - | - | 7162 | 68.8 | 445 | - | 0.07 |
| judgment 1 | 49.7 | 2742 | 86.7 | 47 | 7162 | 76.2 | 2932 | 60.6 | 0.94 |
| judgment 1, read | 95.4 | 165 | - | - | 10059 | - | - | - | - |
| compiled comparison 1 | 98.2 | 56 | - | - | 8313 | - | - | - | - |
| list 1 | 99.1 | 46 | - | - | 7563 | - | - | - | - |
| publication | 99.8 | 13 | - | - | 7052 | - | - | - | - |
| fold 2 (sixth only) | - | - | - | - | - | 49.6 | 26 | - | - |
| plan, placements: discover (sixth only) | - | - | - | - | - | 50.1 | 227 | 11.2 | - |
| plan, placements: check (sixth only) | - | - | - | - | - | 53.9 | 148 | 7.4 | - |
| plan 2 (sixth only) | - | - | - | - | - | 56.3 | 662 | 31.9 | - |
| plan 2, read (sixth only) | - | - | - | - | - | 67.4 | 36 | - | - |
| reduce 2 (sixth only) | - | - | - | - | - | 68.0 | 38 | - | - |
| plain map, read 2 (sixth only) | - | - | - | - | - | 68.6 | 3 | - | - |
| definition sets, re-read 1 (sixth only) | - | - | - | - | - | 68.7 | 11 | 11.4 | - |

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 36.3 | 38 | 2.2 | 47.7 |
| 2 to 4 | 36.0 | 44 | 3.2 | 56.6 |
| 4 to 6 | 37.6 | 47 | 2.8 | 52.2 |
| 6 to 8 | 38.3 | 41 | 2.8 | 56.7 |
| 8 to 10 | 39.9 | 42 | 2.7 | 50.3 |
| 10 to 12 | 39.2 | 41 | 2.8 | 53.3 |
| 12 to 14 | 42.2 | 45 | 3.3 | 53.8 |
| 14 to 16 | 40.5 | 44 | 2.9 | 51.8 |
| 16 to 18 | 42.2 | 44 | 3.3 | 54.9 |
| 18 to 20 | 42.9 | 45 | 3.2 | 55.2 |
| 20 to 22 | 38.7 | 40 | 3.2 | 52.8 |
| 22 to 24 | 43.5 | 46 | 2.8 | 51.9 |
| 24 to 26 | 41.5 | 43 | 2.6 | 51.6 |
| 26 to 28 | 43.5 | 46 | 2.7 | 53.5 |
| 28 to 30 | 41.0 | 44 | 2.6 | 51.7 |
| 30 to 32 | 41.4 | 43 | 2.8 | 54.5 |
| 32 to 34 | 40.5 | 43 | 2.5 | 53.6 |
| 34 to 36 | 40.3 | 42 | 2.7 | 56.1 |
| 36 to 38 | 42.7 | 45 | 2.7 | 52.2 |
| 38 to 40 | 44.0 | 47 | 2.4 | 51.4 |
| 40 to 42 | 44.8 | 47 | 3.0 | 50.8 |
| 42 to 44 | 33.7 | 40 | 3.0 | 54.2 |
| 44 to 46 | 8.6 | 22 | 3.0 | 42.4 |

Over the whole run: workers in the judgment: mean 39.3, most 47; top process 11.0 GiB; all processes 56.7 GiB (sampled, whole run)

- **A judged reader costs 86.7 s of CPU** (sixth pass: 60.6 s). *Reading:* twice as many run at once on the same 64 CPUs, which makes each slower.
- **872 starts waited for the memory budget**, 2,572 s in all (sixth pass: 678 and 2,928 s), while all processes together held at most 56.7 GiB of the 88.
- The store is 46 GiB at the end.

### The estimate of a judging worker

The estimate is 3.5 times the same unit's peak in the plain map. Measured, over 1,242 units:

| Median | 90th percentile | 99th percentile | Largest |
|---|---|---|---|
| 3.07 | 3.31 | 3.43 | 3.50 |

| The five largest | Ratio | Judgment, GiB | Plain map, GiB |
|---|---|---|---|
| `lib/Tooling/InterpolatingCompilationDatabase.cpp` | 3.50 | 0.89 | 0.25 |
| `lib/ARCMigrate/TransZeroOutPropsInDealloc.cpp` | 3.50 | 1.43 | 0.41 |
| `lib/AST/Interp/ByteCodeEmitter.cpp` | 3.48 | 1.14 | 0.33 |
| `lib/AST/Interp/Program.cpp` | 3.47 | 1.11 | 0.32 |
| `unittests/Format/ConfigParseTest.cpp` | 3.46 | 0.97 | 0.28 |

*Reading:* 3.5 is just enough for every unit, and a smaller factor is too small for some. The budget is not used up because the workers do not have their peaks at the same moment.

## Five judgments without six hand edits

**After the run.** Hand edits 2, 9, 10, 13, 14 and 15 were taken back in a copy of the source, and the run's command was used with `--judge-rounds 5` and `--only` the eight units (`five.sh`, a new store). Three more units were needed, because the steps file names things that the eight do not read.

**It ended by itself after 4 of 5 judgments and 7 minutes**, exit 1, stop `rejected` (each spelling was tried): 604 items; 2 of 11 readers accepted, 9 images not parsed.

**With so few units the plan is another one:** 1,202 of 4,641 entities stay, most because their members are defined in units that are not there. So the other errors of this run say nothing about all of clang, and three of the six clashes did not come up. For those, small programs were run with one and with five judgments.

| Hand edit | Place | What the run wrote in the end | In judgment | Needed? |
|---|---|---|---|---|
| 2 | `CommentSema.cpp:1018` | `::abs(` | 3 | **n** |
| 9 | `SemaLookup.cpp:4529` | `::abs(` | 3 | **n** |
| 13 | `SanitizerArgs.cpp:608`, `646`, `661`, `1229`, `1233`, `1237` | `::toString(` | 3; the reader is accepted at the end | **n** |
| 13 | `SanitizerArgs.cpp:266` | as it was; no item | - | **n** |
| 14 | `CXExtractAPI.cpp:103` | `::llvm::json::Value(` | 1 | **n**, by the small program |
| 14 | `ClangScanDeps.cpp:504`, `632` | as it was; no clash here | - | **n**, by the small program |
| 10 | `DiagnosticsYamlTest.cpp`, ten places | as it was; no clash here | - | **y**, by the small program |
| 15 | `StencilTest.cpp:288`, `293`, `298`, `676` | as it was; no clash here | - | **y**, by the small program |

No error of this run names `abs`, `toString`, `Diagnostic`, `Value` or `deref`, so there is no `tried` line of a real place to show. One item says why edit 10 has no clash here: `clang::Diagnostic` itself stays. `TransferTest.cpp` has other errors before `Value`. The readers of edits 2 and 9 do not parse for other reasons, so their `::abs` is written and not accepted.

| Small program | One judgment | Five judgments |
|---|---|---|
| `edit-02-abs` (2, 9, and 13 by its kind) | a list | published in the second: `::abs(` |
| `edit-14-json-value` | a list | published in the second: `neu::json::Value(` |
| `alias-beside-its-class` (`toAPValue.cpp`, next edit 17) | a list | published in the second: `neu::inner::Int` |
| `edit-10-diagnostic` | a list | a list after one: `reference to 'Diagnostic' is ambiguous`, `tried: no spelling at this place` |
| `edit-15-deref` | a list | a list after one: `reference to 'deref' is ambiguous`, `tried: no spelling at this place` |
| `ambiguous-plain-name` (`TransferTest.cpp`, next edit 16) | a list | a list after one: `reference to 'Value' is ambiguous`, the same `tried` line |

- **So the claim holds for half of the kinds.** A name that the move *hides*, or that is of the new namespace already, gets its qualified form from the second or third judgment on.
- **It does not hold where a moved name becomes ambiguous:** the search has no spelling for such a place, with any number of judgments.
- *Reading:* in a run with more judgments hand edits 2, 9, 13, 14 and 17 can go, and 10, 15 and 16 stay until the tool can qualify an ambiguous name that moves.
- What each image has at every place: `analysis/five/places.txt`. The small programs' ends: `small/judgments-1.txt` and `judgments-5.txt`.

## (g) What was not measured

- **Five judgments over all of clang.** The check above has 11 units, and for hand edits 10, 14 and 15 only small programs say what happens.
- A second full run.
- **Whether a run accepts the edits of `hand/next/`.** They were only parsed. One judgment over ten units with them (**after the run**, 6 minutes, exit 1) says nothing about it: 1,209 of 4,809 entities stay because their members are defined in units that are not there, and none of the ten images parses.
- A patch of all of clang, and a compile of the moved tree: the run published nothing.
- Whether `Interpreter` and `LiveVariables` clash when a program is linked, and functions or variables that both sides define. Only classes in headers were searched.
- How much each of the 15 hand edits, or the larger memory budget, did by itself.
- Any spread: one run.

## Files

| Path | What it is |
|---|---|
| `HAND-EDITS.md`, `hand/` | the 15 hand edits; 1 to 10 are also in the earlier passes |
| `hand/next/` | the three edits that this pass asks for; not in the run |
| `small/` | the small programs; `run.sh SLIP WORK [JUDGMENTS]` |
| `places.py` | what each image of a run has at given places of the source |
| `small-array-type/`, `twoways/` | the array of three strings, and the program that reads a unit with and without an option |
| `analysis/` | every table in full |
| `tree.sh`, `run.sh`, `five.sh`, `collect.sh` | the source, the run, the run with five judgments, the tables |
| `who.py`, `workers.py`, `beside.py` | which process judged which reader; its history and the estimates; the steps beside the sixth's |
