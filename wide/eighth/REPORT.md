all of clang, twenty names renamed, 18 hand edits, tool main 76c23ccd5dbb reviewed + front end 3ff0b5617254 (under review there, its PR head; as it is), 1,242 units, 64 CPUs, judgments run 1 (of 3 allowed): judgment y at minute 95.7 (began 50.4); ended by itself y (exit 1, stop `conflicts`); published n; list y: 1,641 items, 1,641 roots, conflicts 0, gaps 1,641 (spelling 0, proof 1,641, no verdict 0), items without a step 1,376; readers accepted 906, refused 336, image not parsed 0, no verdict 0; parsing units with an equal digest 1,235 of 1,242, the other 7 equal in the core; stayers 0 of 14,429; workers 47; peaks 10.8 GiB (top process) / 55.9 GiB (all processes, sampled); built: not built: nothing was published

Every figure is `tool main 76c23ccd5dbb reviewed + front end 3ff0b5617254 (under review there, its PR head; as it is)`, from ONE run, unless it says otherwise. That front-end head has not landed and was narrowed since: section "The narrowed front end". The 18 hand edits are not reviewed. What was done after the run has ended is marked **after the run**. A *reading* is what I conclude from code and counts. Places are relative to `clang`.

**Did it publish? No. But no reader is left that refuses the image by itself. One thing holds it back: 2,173 places of one generated file that nobody confirms.**

- **The seventh pass's four causes are gone.** All 1,242 images parse, every reader has a verdict, no digest differs, and nothing clashes. The front end's cure and the three hand edits did what they were for.
- **What holds the image back is not in the list.** In the part of `AST/Opcodes.inc` with the declarations of the emitters, 2,173 names have the answer "unobserved". An image with one such place is refused as a whole, and then an equal digest no longer speaks for the 336 readers whose records differ. The list has their 1,641 records and not the places.
- **It is a gap of the tool:** a place that one unit reads twice, through two `#include`s, gets no answer. `small/section-twice-in-a-unit` shows it in six small files, with any number of judgments.
- **A hand edit cures the small program:** `hand/next/0019`, a section of its own for each of the two macros. **On the real files it publishes:** moving only `clang::interp` (29 units, 378 entities, tool as in the run) gives the same 2,173 open places without the edit and nothing published; with it, published `y`, judgments run 1, readers 29 of 29 accepted.
- **A second judgment did not run.** More judgments do not help here.

## (b) Beside the seventh pass

| | Fifth pass | Sixth pass | Seventh pass | This pass |
|---|---|---|---|---|
| Hand edits | 7 | 10 | 15 | 18 |
| Readers judged | 1,242 | 938, and 304 after the stop | 1,242 | 1,242 |
| Readers accepted | 500 | not known: no list | 1,238 | 906; the other 336 only wait for the image |
| Readers refused | 0 | not known: no list | 1 | 336 |
| Images not parsed | 742 | 16 of 938; 19 of 1,242 with those after the stop | 1 | 0 |
| Readers without a verdict | not in its report | 2, and the 304 | 2 | 0 |
| Parsing units with an equal digest | 500 of 500 | 917 of 922; 5 equal in the core; 0 different | 1,234 of 1,241; 7 equal in the core; 0 different | 1,235 of 1,242; 7 equal in the core; 0 different |
| Stayers | 1 of 14,495 | 1 of 14,495 | 0 of 14,429 | 0 of 14,429 |
| Items | 6,723 | no list | 230 | 1,641 |
| Roots | 1,163 | no list | 191 | 1,641 |
| Edits `image 1` started from | not in its report | 13,276 | 6,036 | 6,036 |
| Changed lines of the image | 170,640 edits | not written out | 5,976 lines in 2,118 files | not written out |
| Judgment, from minute to minute | 79.2 to 109.1 | 76.2 to the stop at 125.1 | 49.7 to 95.4 | 50.4 to 95.7 |
| The run, minutes | 110.5 | 125.1 (stopped) | 100.1 | 100.3 |
| Workers in the judgment, most | 34 | 24 | 47 | 47 (46 in the samples) |
| Peak of the top process, GiB | 12.6 | 11.9 | 11.0 | 10.8 |
| Peak of all processes, GiB, sampled | 55.7 | 52.7 | 56.7 | 55.9 |

**906 accepted is not worse than 1,238.** In the seventh pass an equal digest spoke for 334 readers over their records; here for 7. The records are as they were (`Changed`: here 271,307, in the seventh 270,543; `DerivedIndeterminate`: here 14,208,548, in the seventh 14,155,835). The rule that counts them differs by case: while some reader is refused for a reason of its own, as four were then, every other reader with an equal digest is counted as accepted. When none is left, the tool asks whether the image could be published, and if not it takes that acceptance back (`sweep/control/conflicts/overrule.rs:119`).

*Reading:* the same places were open in the seventh pass too. Its list of reasons has four readers with `site_unobserved`, as here, and nobody saw it behind the other causes.

## (c) The build

Nothing was published, so nothing was compiled, linked or run. `build.sh`, `built.py`, `tests.sh` and `run-tests.py` are ready for the next pass. The two Python files were tried on a tiny made-up build; the two shell scripts were only checked for their syntax and have **never run**.

One thing the next build will meet (from reading the source, not compiled): `utils/TableGen/RISCVVEmitter.cpp` is part of `clang-tblgen`, which is not in the database. It includes the moved header `clang/Support/RISCVVIntrinsicUtils.h` and says `using namespace clang::RISCV;` in line 31. That line needs an edit by hand, and generators that write `namespace clang` into files would write the old name again.

## (d) The list

`counts.py --summary --conflicts` in full: `analysis/counts.txt`.

| Items | Label | Class / kind | Most readers of one item |
|---|---|---|---|
| 1,504 | gap | proof / `Changed` | 302 |
| 40 | gap | proof / `Added` | 262 |
| 38 | gap | proof / `Removed` | 262 |
| 30 | gap | proof / `DerivedIndeterminate` | 298 |
| 29 | gap | proof / `DerivedChanged` | 272 |

No item is a cause of its own. The tool says of each of the 329 readers with an equal digest: `outcome digest equal, refused all the same: the image is refused for more than its readers`. The other 7 are equal in the core and are accepted for their texts. One item in full, the widest: `analysis/item-in-full.json` (`llvm/ADT/PagedVector.h:152`, `Changed: llvm::PagedVector::clear()`, 302 readers, no step).

### The one cause: a place that a unit reads twice

`lib/AST/Interp/ByteCodeEmitter.h:99` and `EvalEmitter.h:129` both include the generated `Opcodes.inc` inside a class, each with its own macro. 247 sections of the file are for both:

```cpp
#if defined(GET_EVAL_PROTO) || defined(GET_LINK_PROTO)
bool emitAddSint8(const SourceInfo &);
```

`Compiler.cpp` and `Context.cpp` read both headers, so they read each of these lines twice.

| Names of the file in the last image | Places | Answer |
|---|---|---|
| in these sections | 2,173 | unobserved |
| elsewhere | 18,368 | confirmed |
| elsewhere | 2,829 | left to the readers |

- **Most are `SourceInfo` (1,439) and `uint32_t` (460).** None has an edit: the name can stay as it is, since the class around it moves too.
- **Four readers carry the reason `site_unobserved`:** `Compiler.cpp`, `Context.cpp`, `ByteCodeEmitter.cpp` and `EvalEmitter.cpp` of `lib/AST/Interp`. Each of them is accepted.
- **The other four open places do not count.** They are the directives `using namespace driver;` in `MultilibBuilder.cpp:18`, `ToolChain.cpp:54`, `CompilerInvocation.cpp:106` and `MultilibBuilderTest.cpp:24`, and the tool leaves a directive's name open on purpose.
- **Where it is decided:** `sweep.rs:499` (`whole`) wants an answer for every place, `sweep/gate.rs:166` then has no set of readers "but for which" the image could be published, and `overrule.rs:119` takes the acceptance back. I did not find out which line leaves a place that is read twice without an answer.
- **The step that is offered does not help.** The proposed steps are `stay` for widely used names such as `clang::RecursiveASTVisitor`. *Reading:* they treat the records and not the cause.

| Small program (**after the run**) | One judgment | Five judgments |
|---|---|---|
| `section-twice-in-a-unit`: two headers include one section, one unit reads both | a list | **a list after two: "each reader accepts what it reads, and the image as a whole is refused"**, open: the one line read twice |
| `section-two-units`: the same without that unit | a list | published in the second |
| `section-one-class`: only one class includes it | a list | published in the second |
| `section-of-its-own`: the first program with a section for each macro | a list | published in the second |
| `section-twice-only`: one unit, a file with no macros, read twice | a list | a list after one; **another cause:** the image does not parse |
| `control-two-sections`: the same with two files | published | published |

The small list names the place (`proof` / `slot`, `Unobserved`). In the small program its record in `site-ladders` is the same as in the run: `unedited`, no candidates, no refutation, `unobserved`.

**Which it is:**

1. **A gap of the tool:** a place that one unit reads twice, in two classes, has no answer.
2. **A second gap:** when an image is refused as a whole, the list should say so and name the places. This one has 1,641 items and none of them is about it.
3. **A hand edit until then, `hand/next/0019`:** `#ifdef GET_EVAL_PROTO` and `#ifdef GET_LINK_PROTO`, each with its own copy of the lines, in `Opcodes.inc` and in its generator `ClangOpcodesEmitter.cpp`. **After the run:** it applies to the stand-in with the 18 edits; the text after preprocessing is the same for each of the four macros; and the edited generator, compiled and linked, writes exactly the edited file. 

   *On the real files* (`tool main 76c23ccd5dbb reviewed + front end 3ff0b5617254 (under review there, its PR head; as it is)`): the 27 units of `lib/AST/Interp` with its tests and the two other users in `lib/AST`, `clang::interp` -> `clang::interp_moved`, 378 entities, one judgment allowed.

   | | The tree as the run had it | With `0019`'s `Opcodes.inc` |
   |---|---|---|
   | Readers accepted | 29 of 29 | 29 of 29 |
   | Open places | 2,173, all in `Opcodes.inc`, all `unobserved` | 0 |
   | Published | n ("the image as a whole is refused") | y, 59 files, in judgment 1 |

   It is a smaller move than the run's (`clang::interp`, not all of `clang`), and the edited generator was not in it: no unit there reads it. A move of all `clang` names over only `lib/AST` was tried too and says nothing about the edit: 111 of its 113 units do not parse, with or without it, because the rest of clang is not there to move with them.

## (e) The second judgment

It did not run. After the first the search said: "each spelling that the search has for what is rejected was tried, and readers still reject the image". So no place got a new spelling, and readers accepted in 1 and in 2 cannot be compared.

## The narrowed front end

The front end's unit was narrowed while the run went on. The run above has the front end at `3ff0b5617254`, an unlanded head that was since narrowed. The figures here are `tool main 76c23ccd5dbb reviewed + front end 18ee6cfd5249 (under review there, its PR head; as it is)` unless they say otherwise.

**Yes: both real units get a verdict, and no digest that could be compared differs between the two heads.**

| Judged run, `--judge-rounds 1` | Readers | Accepted | Refused | Not parsed | Without a verdict |
|---|---|---|---|---|---|
| `lib/Driver` + `lib/Basic` + `ParsedAttr.cpp` and 4 units that the steps file needs, `clang` -> `llvm` | 148 | 99 | 32 | 17 | **0** |
| `ParsedAttr.cpp`, `Attributes.cpp`, `AttrImpl.cpp`, only `clang::attr` moved | 3 | 3 | 0 | 0 | **0** (published) |
| The same 3, control: front end `4e74e6cc81`, which that Slip main pins | 3 | 2 | 0 | 0 | **1** (`ParsedAttr.cpp`) |

- `Gnu.cpp`: has its verdict in the first run, and its outcome digest is equal (4,032 groups).
- `ParsedAttr.cpp`: in the first run its image does not parse (see below), which hides the question. So the small move: accepted. The control shows that this move does reach the fault: "pre-image: its digests are not those of the map shard (first: derived `AttrParsedAttrImpl.inc`; 1 differ)".
- 99 of 148 here (54 by the records, 45 by an equal digest over the records, `Gnu.cpp` among these) against 146 of the same 148 in the main run, where `Gnu.cpp` and `ParsedAttr.cpp` were both accepted. That is the smaller set of units, not the front end: the same 148 units with the run's own front end (`3ff0b5617254`) also give 99, 32, 17 and 0, and the same 408 items. In all 148 the stored verdict and outcome digest are the same, apart from the digest that has the front end's path in it.

**Digests of the unchanged source**, as the survey stored them, for the 148 units that both runs have: 79,356 of 79,356 groups are equal (class, file, digest, count; the path of the front end's own headers taken out). (`presrc.py`.) The digest of a whole unit has that path in it and cannot be compared. Of the *moved* text, compared between the two runs over the same 148 units: 69,128 of 69,128 groups equal, in the 131 units that parse. Against the main run the moved text was not compared, because it moved more files.

| Read both ways with each tool (`../seventh/twoways`) | The map's options | and `odr_uses` | All options of a judging job |
|---|---|---|---|
| `small-array-type/m.cpp`, declared and derived | `e3a078ecb3d2`, `fcb7e2a8df13` | the same | the same |
| `Gnu.h` in `Gnu.cpp`, declared (117 units) and derived (76) | `a770b62a8384`, `b1a619d9db7a` | the same | the same |
| `AttrParsedAttrImpl.inc` in `ParsedAttr.cpp`, declared (3,272) and derived (2,524) | `495644dc4e80`, `54ee947ab636` | the same | the same |

The tool with the head of the run gives these same values in all nine readings.

## Two questions

Asked after the report was read. The source agrees with the reading of the place read twice: in `slip_verify/src/run/migration.rs` `CheckedSites::add` takes a reading only if `self.locations.insert(physical)` is true. The second candidate at the same place answers `Unobserved`. It also returns before `rejected_by_reader` is written, so the place has no reader to be named with.

**1. Why the wide list does not name the open places.** They are in the wide run's `summary.json` (`unpublished.slots`: 2,177) and not in its `conflicts.json`. It is one path in both runs. The list makes an item `proof` / `slot` only if it has no other item (`sweep/control/conflicts.rs:1956`, `if items.is_empty() && out.is_empty()`).

- Small program: all 3 readers are accepted by themselves, nothing else is listed, and the slot is. With `--judge-rounds 3` the item is there (`Unobserved`, `ops.inc` line 2, step `stay legacy::interp::Info`), after 2 judgments.
- Wide run: 336 readers need the outcome digest to be accepted. The open places take that from them, so they are refused again and give 1,641 items. The list is not empty, and the places that caused it are left out.
- The same with one judgment of `section-twice-in-a-unit`: the two readers that do not parse are listed, the open place is only in `unpublished.slots`.
- The two sentences differ for the same reason: readers still refused gives "each spelling ... was tried" (`Stop::Rejected`), none refused gives "the image as a whole is refused" (`Stop::GateRejected`).

So a list from a run with refused readers can hide its own cause. Look at `unpublished.slots` first.

**2. What the second judgment changed.** A new spelling, and not at `Info`. It is the bare `using namespace legacy;` of my small programs:

| | `using namespace legacy;` in the `.cpp` files | `Info` in `ops.inc`, line 2 |
|---|---|---|
| Judgment 1 | left as `legacy`; the unit does not parse ("expected namespace name") | `blinded`: no reader could say |
| Judgment 2 | `::neu` | `confirmed`, with no edit of its own |

Without that line the three programs that publish do so in their **first** judgment (`small/*-no-bare`), and `section-twice-in-a-unit-no-bare` names the slot after its first. The second judgment was a property of my programs, not of the hand edit.

In the wide run judgment 1 had 0 readers that did not parse and the search had nothing to propose. So nothing seen there asks for a second judgment of 46 minutes. That is a forecast for the next pass, not a measurement.

## (f) Time and memory by step

| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Seventh: from minute | Seventh: wall, s | Seventh: CPU s a unit | Wall / seventh |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 645 | 31.9 | 64 | 34 | 0.0 | 644 | 31.8 | 1.00 |
| survey, read | 10.8 | 56 | - | - | 647 | 10.8 | 56 | - | 1.00 |
| survey, placements: discover | 11.7 | 172 | 8.5 | 64 | 958 | 11.7 | 172 | 8.5 | 1.00 |
| survey, placements: check | 14.6 | 176 | 8.7 | 64 | 1054 | 14.6 | 167 | 8.2 | 1.05 |
| survey, placements: rediscover | 17.5 | 27 | 7.1 | 64 | 1062 | 17.3 | 27 | 7.2 | 1.00 |
| survey, with placements | 17.9 | 556 | 26.9 | 64 | 1066 | 17.8 | 552 | 26.8 | 1.01 |
| fold 1 | 27.2 | 24 | - | - | 1307 | 27.0 | 23 | - | 1.04 |
| plan, placements: discover | 27.6 | 228 | 11.3 | 64 | 1307 | 27.4 | 224 | 11.1 | 1.02 |
| plan 1 | 31.4 | 646 | 31.7 | 64 | 1329 | 31.1 | 630 | 31.1 | 1.03 |
| plan 1, read | 42.2 | 36 | - | - | 2744 | 41.6 | 36 | - | 1.00 |
| reduce 1 | 42.8 | 35 | - | - | 3946 | 42.2 | 35 | - | 1.00 |
| plain map | 43.4 | 393 | 19.5 | 64 | 3759 | 42.8 | 382 | 18.9 | 1.03 |
| plain map, read 1 | 49.9 | 2 | - | - | 3934 | 49.1 | 2 | - | 1.00 |
| image 1 | 49.9 | 30 | - | - | 6991 | 49.2 | 30 | - | 1.00 |
| judgment 1 | 50.4 | 2716 | 85.9 | 46 | 6992 | 49.7 | 2742 | 86.7 | 0.99 |
| judgment 1, read | 95.7 | 154 | - | - | 8621 | 95.4 | 165 | - | 0.93 |
| compiled comparison 1 | 98.3 | 58 | - | - | 7497 | 98.2 | 56 | - | 1.04 |
| list 1 | 99.2 | 49 | - | - | 6730 | 99.1 | 46 | - | 1.07 |
| publication | 100.0 | 16 | - | - | 6416 | 99.8 | 13 | - | 1.23 |

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 36.6 | 38 | 2.1 | 47.5 |
| 2 to 4 | 37.8 | 41 | 3.2 | 55.9 |
| 4 to 6 | 35.4 | 38 | 3.2 | 52.6 |
| 6 to 8 | 37.9 | 40 | 3.0 | 51.5 |
| 8 to 10 | 39.4 | 43 | 2.6 | 54.3 |
| 10 to 12 | 39.6 | 41 | 2.9 | 54.5 |
| 12 to 14 | 40.9 | 44 | 3.3 | 51.7 |
| 14 to 16 | 40.2 | 44 | 3.3 | 53.9 |
| 16 to 18 | 42.8 | 45 | 3.3 | 53.3 |
| 18 to 20 | 43.1 | 45 | 3.2 | 55.7 |
| 20 to 22 | 38.9 | 42 | 3.2 | 51.9 |
| 22 to 24 | 42.5 | 46 | 2.8 | 53.3 |
| 24 to 26 | 42.1 | 44 | 2.6 | 50.0 |
| 26 to 28 | 42.9 | 45 | 2.6 | 55.6 |
| 28 to 30 | 42.2 | 45 | 2.6 | 51.7 |
| 30 to 32 | 41.6 | 45 | 2.9 | 53.9 |
| 32 to 34 | 40.8 | 43 | 2.8 | 54.4 |
| 34 to 36 | 40.8 | 43 | 2.8 | 53.2 |
| 36 to 38 | 42.8 | 46 | 2.7 | 54.5 |
| 38 to 40 | 43.8 | 46 | 2.5 | 51.6 |
| 40 to 42 | 44.2 | 46 | 3.0 | 50.5 |
| 42 to 44 | 32.3 | 39 | 3.0 | 53.1 |
| 44 to 46 | 5.8 | 15 | 2.5 | 32.7 |

- **The steps took as long as in the seventh pass.** A judged reader costs 85.9 s of CPU (86.7 s then).
- **876 starts of the judgment waited for the memory budget**, 2,571 s in all (872 and 2,572 s then); 19 starts of the plain map, 19 s. All processes together held at most 55.9 GiB of the 88.
- **`verify estimate:` lines: none.** `run.log` has no line with that text. The estimate against the measured peak is in `analysis/workers.md`: 3.5 times the plain map's peak; measured median 3.06, 90th percentile 3.31, 99th 3.43, largest 3.51.
- One unit, `lib/AST/ItaniumCXXABI.cpp` with 3.51, was above its estimate for the first time.
- The store is 47 GiB at the end.

## (g) What was not measured

- **A build of the moved tree**, its link, `hello` and the tests: nothing was published. Whether the moved clang compiles and links is still open.
- **Whether all of clang publishes with `hand/next/0019`.** A second full run was not part of this pass.
- Which line of the tool leaves a place without an answer when a unit reads it twice.
- Whether other generated files of clang have the same form. In this run only `Opcodes.inc` has open places.
- What the two extra judgments would have done: the search ended after one.
- Any spread: one run.

## Files

| Path | What it is |
|---|---|
| `HAND-EDITS.md`, `hand/` | the 18 hand edits of the run |
| `hand/next/0019` | the edit that this pass asks for; not in the run |
| `small/` | the small programs; `run.sh SLIP WORK [JUDGMENTS]`; `judgments-1.txt`, `judgments-5.txt` |
| `small-array-type/` | the array of three strings, read with and without an option |
| `analysis/` | every table in full |
| `tree.sh`, `parse-edited.sh`, `run.sh` | the source and the run |
| `part.sh` | the run for some folders only, with one judgment |
| `build.sh`, `built.py`, `tests.sh`, `run-tests.py` | for a pass that publishes; not used here |
