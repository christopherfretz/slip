all of clang with 100 added units (1,792 headers, 33 dropped), twenty-three renames, 19 hand edits, tool = tool main c0cc385c619c (+ WP-1135's branch 16183171c7cf, approved) at the landed front end 4e74e6cc8194, 1,342 units: published y at minute 100.6; list: 0 items, collision/declaration 0, without a step 0; readers accepted 1,342, refused 0, no verdict 0; wholly by kiln++: objects 3,128 of 3,129 (g++'s for: `X86RegisterInfo.cpp`); linked y; hello C++ crashes 0 of 40; tests 18,214 / 1, shards crashed 0; names defined on both sides 1,088, none of them by the move (the ninth pass: 1,088 unmoved, 1,093 moved)

Every figure is `tool main c0cc385c619c (+ WP-1135's branch 16183171c7cf, approved) at the landed front end 4e74e6cc8194`, from ONE run, unless it says otherwise. Machine: AMD EPYC 9555P, 64 CPUs, 125 GiB. The hand edits are not reviewed. A *reading* is what I conclude from code and counts. The ninth pass's figures are its report's, with its older tool.

**The answer: yes, twice.** With LLVM's headers declared by added units and the three classes renamed by `slip rename`, all of clang publishes in one judgment, and the moved clang, built wholly by `kiln++`, is a right program by every check made here.

- **The crash of the ninth pass is gone:** hello in C++ 0 failures of 40 (ninth: 30 of 30 at `-O1` and above), and the 23 tests lost there run and pass.
- **No fourth clash came up.** The added units put 1,792 of LLVM's headers before the run, and it lists nothing.
- **The renames must be made before the run.** The steps file checks a `rename` line, it does not carry it out.
- **One more line was needed in the build, and not because of this move:** `Options.td`, see section (d).
- **The added units are cheap:** 110 of 4,879 CPU minutes, and about three minutes of wall time.

## Before the run

- **The check of the tool:** the eighth pass's small program with the array type, through `slip migrate run`: a verdict at the first judgment, **y** (one judgment, published, decided by the records, nothing undecided).
- **The stand-in** is the ninth pass's: twenty renames and nineteen hand edits. All 1,243 entries of its database parse with 0 errors.
- **The three new renames were made before the run, by `slip rename`, and not by the steps file.** A `rename` line in a steps file does not rename. It checks that the rename was made. If not, the run ends with exit 3 and the words: "`rename` in line 1 of the steps file is not applied: `legacy::LiveVariables` is still there; run slip rename --from … --write". So the three were made in one call of `slip rename --renames` over the 22 units that hold them (`rename-three.sh`): accepted, nothing refused, nothing left. They are 199 places (`LiveVariables` 60, `Interpreter` 113, `Dependence` 26) in 189 lines of 19 files, in about four minutes. The steps file keeps the three lines as the run's check.
- **The added units** come from `added-units.py`: one for each header directory of `llvm/include/llvm`, and one for the interpreter's private header. Each parses whole. LLVM's side of the three clashes is in them: `LiveVariables` in `see-CodeGen.cpp`, `Dependence` in `see-Analysis.cpp`, `Interpreter` in `see-private-Interpreter.cpp`. The table and the 33 dropped headers, each with its first error: [`analysis/added-units.md`](analysis/added-units.md).

## (b) Beside the ninth pass

| | Fifth pass | Sixth pass | Seventh pass | Eighth pass | Ninth pass | This pass |
|---|---|---|---|---|---|---|
| Hand edits | 7 | 10 | 15 | 18 | 19 | 19 |
| Readers judged | 1,242 | 938, and 304 after the stop | 1,242 | 1,242 | 1,242 | 1,342 (1,242 of clang, 100 added) |
| Readers accepted | 500 | not known: no list | 1,238 | 906; the other 336 only waited for the image | 1,242 | 1,342 |
| Readers refused | 0 | not known: no list | 1 | 336 | 0 | 0 |
| Images not parsed | 742 | 16 of 938; 19 of 1,242 with those after the stop | 1 | 0 | 0 | 0 |
| Readers without a verdict | not in its report | 2, and the 304 | 2 | 0 | 0 | 0 |
| Parsing units with an equal digest | 500 of 500 | 917 of 922; 5 equal in the core; 0 different | 1,234 of 1,241; 7 equal in the core; 0 different | 1,235 of 1,242; 7 equal in the core; 0 different | 1,235 of 1,242; 7 equal in the core; 0 different | 1,335 of 1,342; 7 equal in the core (the same seven); 0 different |
| Stayers | 1 of 14,495 | 1 of 14,495 | 0 of 14,429 | 0 of 14,429 | 0 of 14,429 | 0 of 14,429 |
| Items | 6,723 | no list | 230 | 1,641 | 0: published | 0: published |
| Roots | 1,163 | no list | 191 | 1,641 | 0 | 0 |
| Open places | not in its report | not in its report | not in its report | 2,177: 2,173 that counted, and 4 directives | 0 that count | 0 that count |
| Edits `image 1` started from | not in its report | 13,276 | 6,036 | 6,036 | 6,036 | 6,036 |
| Changed lines of the image | 170,640 edits | not written out | 5,976 lines in 2,118 files | not written out | 5,970 lines in 2,118 files | 5,970 lines in 2,118 files |
| Judgment, from minute to minute | 79.2 to 109.1 | 76.2 to the stop at 125.1 | 49.7 to 95.4 | 50.4 to 95.7 | 50.0 to 93.3 | 51.3 to 96.2 |
| The run, minutes | 110.5 | 125.1 (stopped) | 100.1 | 100.3 | 97.6 | 100.6 |
| Workers in the judgment, most | 34 | 24 | 47 | 47 (46 in the samples) | 50 | 55 |
| Peak of the top process, GiB | 12.6 | 11.9 | 11.0 | 10.8 | 13.5 | 13.4 |
| Peak of all processes, GiB, sampled | 55.7 | 52.7 | 56.7 | 55.9 | 60.7 | 59.9 |

The patch changes as many lines in as many files as the ninth pass's. The records accept 1,006 readers; for the other 336 the outcome digest decides: equal for 329, equal in the core for 7.

### What the added units cost

| Step | Clang: units | CPU, min | CPU s a unit | Largest worker, MiB | Added: units | CPU, min | CPU s a unit | Largest worker, MiB |
|---|---|---|---|---|---|---|---|---|
| survey | 1,242 | 668.6 | 32.3 | 1,512 | 100 | 15.3 | 9.2 | 1,009 |
| survey, placements: discover | 1,242 | 175.6 | 8.5 | 908 | 100 | 4.4 | 2.6 | 353 |
| survey, placements: check | 1,242 | 171.0 | 8.3 | 493 | 100 | 4.9 | 2.9 | 417 |
| survey, placements: rediscover | 176 | 21.1 | 7.2 | 554 | 0 | 0.0 | 0.0 | 0 |
| survey, with placements | 1,242 | 565.0 | 27.3 | 1,594 | 100 | 12.1 | 7.2 | 962 |
| plan, placements: discover | 1,242 | 234.0 | 11.3 | 952 | 100 | 6.0 | 3.6 | 535 |
| plan 1 | 1,242 | 657.1 | 31.7 | 1,880 | 100 | 13.2 | 7.9 | 957 |
| plain map | 1,242 | 396.2 | 19.1 | 1,212 | 100 | 10.8 | 6.5 | 817 |
| judgment 1 | 1,242 | 1880.4 | 90.8 | 3,377 | 100 | 43.2 | 25.9 | 2,287 |
| **all** | | **4769** | | | | **110** | | |

The dearest added units in the last step: `see-CodeGen.cpp` 107 s, 2287 MiB, `see-Analysis.cpp` 88 s, 1954 MiB, `see-Transforms-IPO.cpp` 84 s, 1518 MiB, `see-ExecutionEngine-Orc.cpp` 65 s, 1449 MiB, `see-Passes.cpp` 65 s, 1654 MiB

The top process peaked at 13.4 GiB (ninth: 13.5) and all processes at 59.9 GiB (ninth: 60.7): the added units are not seen there. Wall time by step:

| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Ninth: from minute | Ninth: wall, s | Ninth: CPU s a unit | Wall / ninth |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 666 | 30.6 | 64 | 35 | 0.0 | 640 | 31.5 | 1.04 |
| survey, read | 11.1 | 57 | - | - | 657 | 10.7 | 56 | - | 1.02 |
| survey, placements: discover | 12.1 | 175 | 8.0 | 64 | 972 | 11.6 | 171 | 8.4 | 1.02 |
| survey, placements: check | 15.0 | 170 | 7.9 | 64 | 1072 | 14.5 | 165 | 8.2 | 1.03 |
| survey, placements: rediscover | 17.8 | 28 | 7.2 | 64 | 1080 | 17.2 | 27 | 7.1 | 1.04 |
| survey, with placements | 18.3 | 572 | 25.8 | 64 | 1081 | 17.7 | 551 | 26.7 | 1.04 |
| fold 1 | 27.8 | 24 | - | - | 1330 | 26.9 | 23 | - | 1.04 |
| plan, placements: discover | 28.2 | 232 | 10.7 | 64 | 1330 | 27.3 | 230 | 11.4 | 1.01 |
| plan 1 | 32.1 | 653 | 30.0 | 64 | 1351 | 31.1 | 646 | 31.6 | 1.01 |
| plan 1, read | 43.0 | 36 | - | - | 2804 | 41.9 | 36 | - | 1.00 |
| reduce 1 | 43.6 | 35 | - | - | 4016 | 42.5 | 35 | - | 1.00 |
| plain map | 44.2 | 393 | 18.2 | 64 | 3826 | 43.1 | 384 | 19.0 | 1.02 |
| plain map, read 1 | 50.7 | 2 | - | - | 3939 | 49.5 | 2 | - | 1.00 |
| image 1 | 50.8 | 30 | - | - | 7011 | 49.5 | 30 | - | 1.00 |
| judgment 1 | 51.3 | 2699 | 86.0 | 55 | 7012 | 50.0 | 2600 | 88.5 | 1.04 |
| judgment 1, read | 96.2 | 161 | - | - | 8665 | 93.3 | 156 | - | 1.03 |
| compiled comparison 1 | 98.9 | 57 | - | - | 7558 | 95.9 | 55 | - | 1.04 |
| list 1 | 99.9 | 30 | - | - | 9310 | 96.8 | 32 | - | 0.94 |
| publication | 100.4 | 15 | - | - | 6355 | 97.4 | 15 | - | 1.00 |

*Reading:* the two runs differ in their tool and front end too, so the three minutes are not the added units' alone.

## (c) The added units

- `llvm/include/llvm` has 1,824 headers: 1,791 of them went into 99 units, one for each directory. The 100th unit includes the interpreter's private header. So 1,792 of 1,825.
- 46 headers do not parse alone. 13 of them parse after their directory's other headers and went in. 33 were dropped: 18 need `atlbase.h`, the others `gmock`, another system's headers, or an include that they do not make themselves. The list with the first error of each: [`analysis/added-units.md`](analysis/added-units.md).
- Every added unit is accepted, and none brought an item of its own. The readers that the records accept are 100 more than in the ninth pass (1,006, then 906); the 336 others are as many as then.

**Which clashes would have been listed without the three renames? The records of this run do not show it.** They show only that LLVM's three classes are declared in the database now, each in the unit named above. A small program with one such unit does make this tool refuse (`collision/declaration`, with the step `rename legacy::LiveVariables LiveVariables_legacy class`). I also tried the real classes: clang's `LiveVariables.cpp` and `Interpreter.cpp` with the three added units, on the tree before the three renames. That says nothing: with so few units all 2,886 names stay, so nothing moves into a clash.

## (d) The build, wholly by `kiln++`

`-std=gnu++23 -O3 -DNDEBUG`, libstdc++ 13. `git apply --check` on a fresh copy: clean. Then the ninth pass's two edits after the move. **Built twice.** The first build needed two repairs by hand (the traps below). Then the mended scripts built everything again from a fresh copy, with nothing done by hand: no compile and no link failed, 10 minutes in all, and every check below came out the same, down to the set of the 1,088 symbols. The figures are that second build's.

| | Objects by `kiln++` | By g++ 13 | CPU, min | Median / slowest, s of CPU | Largest compile, MiB |
|---|---|---|---|---|---|
| LLVM's own libraries, googletest, TableGen | 1,874 of 1,875 | `X86RegisterInfo.cpp`: overflows in the unmoved tree too, section (e) | 119 | 3.2 / 128 | 682 |
| clang's libraries and programs | 988 of 988 | none | 144 | 7.5 / 70 | 516 |
| clang's unit tests | 266 of 266 | none | 57 | 13.3 / 54 | 654 |

`who-made.py` compares every object on the disk with the log of the compiler calls: 3,128 of 3,129 C++ objects are `kiln++`'s and no build rule names g++. 69 of LLVM's sources are compiled at gnu++20, as in the ninth pass.

| Check | Ninth, unmoved | Ninth, moved | This pass, moved |
|---|---|---|---|
| Linked; `--version`; hello in C | y; y; y | y; y; y | y; y; y |
| hello in C++, ten times at each of `-O0`, `-O1`, `-O2`, `-O3`: failed | 0 of 40 | 30 of 40: all at `-O1` to `-O3` | **0 of 40** |
| Test programs built and run whole | 28 of 28 | 28 of 28 | 28 of 28 |
| Tests passed / failed | 18,214 / 1 | 18,191 / 1 | **18,214 / 1** |
| Shards that crashed | 0 | 15 | **0** |
| Symbols that clang's and LLVM's libraries both define | 1,088 | 1,093 | **1,088** |

- **The failing test** is `ASTNodeKind.Name`, as in the unmoved tree. No unit and no test differs from the unmoved tree, so it was not built again.
- **The symbols.** So the five of the ninth pass are not subtracted here but looked for: the 1,088 are all weak, none names `LiveVariables`, `Interpreter` or `Dependence`, and of the 78 names that both sides declare only LLVM's own types occur, which clang uses (`StringRef`, `Error`, …). All of them: [`analysis/both-sides.txt`](analysis/both-sides.txt).

**Two traps in the build, neither from this move:**

1. **`Options.td` still spells `TargetOptions`.** The first rename of the twenty changed the class to `TargetOptions_clang` in the generated `Options.inc`, but not in `Options.td`, because no unit reads that file. When make links a generator again, it writes `Options.inc` from the old text, and `CompilerInvocation.cpp` does not compile: "no member named 'AMDGPUPrintfKind' in 'llvm::TargetOptions'". This happened here once. I put the published `Options.inc` back and built again. *Reading:* the unmoved tree would fail in the same way, and the cure is that one line of `Options.td`. `moved.sh` now links both generators first, and the second build did not meet this.
2. **The top `Makefile` may run CMake again**, which writes g++ 13 back into every rule and removes clang's generated files. That happened while LLVM's libraries were built: five objects were g++'s. `who-made.py` found them, and they were built again by `kiln++`. The scripts now go through `Makefile2` only, and the second build did not meet this either.

The steps with their times: [`analysis/kiln-build/steps.txt`](analysis/kiln-build/steps.txt); the first build's, both traps included: [`steps-first.txt`](analysis/kiln-build/steps-first.txt).

## (e) The front end's file

`lib/Target/X86/X86RegisterInfo.cpp`: stack overflow **y** at `-O3` after 14 min 43 s and **y** at `-O0` after 14 min 29 s. The evaluator's repeating frames: [`analysis/x86-register-info.md`](analysis/x86-register-info.md).

## (f) What was not measured

- Which of the three clashes the run would list on the real tree without the renames (section (c)).
- The unmoved tree with this `kiln++`: its figures are the ninth pass's, with an older front end.
- clang's own lit tests (`check-clang`). Only its unit tests and the hello programs ran.
- The 33 dropped headers, and LLVM's private headers except the interpreter's. A clash with a name that only these declare is still not found.
- Any spread: one run.
- A build with g++ or clang of this moved tree: out of this unit.
- Why `X86RegisterInfo.cpp` takes a quarter of an hour: two small programs with the same pattern of globals compile in 0.02 s.

## Files

| Path | What it is |
|---|---|
| `added-units.py`, `analysis/added-units.md` | the added units and the dropped headers |
| `rename-three.sh`, `hand/0020-…patch` | the three renames, and what they changed |
| `tree.sh`, `parse-edited.sh`, `steps`, `run.sh`, `collect.sh`, `added-cost.py` | the source, the run, its tables |
| `prebuild.sh`, `moved.sh`, `kiln-cxx.py`, `who-made.py` | the build by `kiln++`, and which compiler made each object |
| `x86-register-info.sh` | the front end's file |
| `analysis/` | the run's tables in full; `analysis/kiln-build/` the build |
