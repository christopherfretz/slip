all of clang, twenty names renamed, 19 hand edits, tool = main 5e1a7d032b81 + front end 18ee6cfd5249 (unlanded), 1,242 units, 64 CPUs, judgments run 1 (of 3 allowed): judgment y at minute 93.3 (began 50.0); ended by itself y (exit 0); published y (2,118 files); list n: 0 items, 0 roots, conflicts 0, gaps 0, items without a step 0; readers accepted 1,242, refused 0, image not parsed 0, no verdict 0; parsing units with an equal digest 1,235 of 1,242, the other 7 equal in the core; stayers 0 of 14,429; workers 50; peaks 13.5 GiB (top process) / 60.7 GiB (all processes, sampled); built with our own toolchain (kiln++ of the same front-end commit, gnu++23, libstdc++ 13): moved tree objects 1,246 of 1,246 (980 of clang, 266 of its tests), linked y, and with LLVM's own libraries from g++ 13 hello y and tests 18,214 of 18,215, all as in the unmoved tree; BUT THE MOVED CLANG IS NOT CORRECT: with LLVM's own libraries from kiln++ too it crashes on hello C++ at -O1 and above (unmoved: never), and 23 tests are lost in 15 crashed shards, because `clang::LiveVariables` became a second `llvm::LiveVariables`, which no unit of the run declares; built with the cross-toolchain (g++ 13): objects 980 of 980; linked y; hello y; tests 18,214 of 18,215 in 28 programs (the one fails unmoved too); hand edits after the move 1 (13 more lines for the texts of generators)

Every figure is `tool = main 5e1a7d032b81 + front end 18ee6cfd5249 (unlanded)`, with nineteen hand edits, from ONE run, unless it says otherwise. The front-end commit is under review there. The hand edits are not reviewed. The *unmoved tree* is the run's input, with the twenty renames and the 19 edits. A *reading* is what I conclude from code and counts. Places are relative to `clang`.

**Did all of clang publish? Yes, in one judgment: 14,429 of 14,429 names moved, and every one of the 1,242 readers accepts.**

- **The 2,173 places that held back the eighth pass are closed.** *Reading:* the nineteenth edit did it. The tool and the front end are newer than then, too; but the eighth pass closed the same places with this edit alone, with its own tool, in a move of `clang::interp`. The run began from the same 6,036 edits, and the digests came out as then.
- **The moved clang builds, but it is not correct: it has two classes `llvm::LiveVariables`.** LLVM's code generator has a class of that name, and clang's own got the same name by the move. The linker says nothing and uses clang's destructor for both. With LLVM's own libraries built by `kiln++`, the moved clang crashes on a small C++ program at `-O1` and above; the unmoved one does not. Renaming clang's class cures it (section (c)).
- **The run could not see this.** None of its 1,242 units declares LLVM's class. That is the known limit: a clash is found *within the database*. In a small example, one added unit that only includes LLVM's header makes the run refuse, with the rename as the next step.
- **Two more classes clash in the same way:** `Interpreter` and `Dependence`. Nothing failed because of them here.
- **Every unit that builds unmoved builds moved too**, with our own toolchain and with g++ 13.
- **With g++ 13 the moved clang passes its unit tests** as the unmoved one does; the clash is there, but that build does not trip over it. It needs one line by hand, in a generator's source that the run's database does not show.
- **The patch alone is not the whole move.** The generators and three `.td` files still hold the old name in their texts. A build that writes the generated files again needs 13 more lines.

## (b) Beside the eighth pass

| | Fifth pass | Sixth pass | Seventh pass | Eighth pass | This pass |
|---|---|---|---|---|---|
| Hand edits | 7 | 10 | 15 | 18 | 19 |
| Readers judged | 1,242 | 938, and 304 after the stop | 1,242 | 1,242 | 1,242 |
| Readers accepted | 500 | not known: no list | 1,238 | 906; the other 336 only waited for the image | 1,242 |
| Readers refused | 0 | not known: no list | 1 | 336 | 0 |
| Images not parsed | 742 | 16 of 938; 19 of 1,242 with those after the stop | 1 | 0 | 0 |
| Readers without a verdict | not in its report | 2, and the 304 | 2 | 0 | 0 |
| Parsing units with an equal digest | 500 of 500 | 917 of 922; 5 equal in the core; 0 different | 1,234 of 1,241; 7 equal in the core; 0 different | 1,235 of 1,242; 7 equal in the core; 0 different | 1,235 of 1,242; 7 equal in the core; 0 different |
| Stayers | 1 of 14,495 | 1 of 14,495 | 0 of 14,429 | 0 of 14,429 | 0 of 14,429 |
| Items | 6,723 | no list | 230 | 1,641 | 0: published |
| Roots | 1,163 | no list | 191 | 1,641 | 0 |
| Open places | not in its report | not in its report | not in its report | 2,177: 2,173 that counted, and 4 directives | 0 that count |
| Edits `image 1` started from | not in its report | 13,276 | 6,036 | 6,036 | 6,036 |
| Changed lines of the image | 170,640 edits | not written out | 5,976 lines in 2,118 files | not written out | 5,970 lines in 2,118 files |
| Judgment, from minute to minute | 79.2 to 109.1 | 76.2 to the stop at 125.1 | 49.7 to 95.4 | 50.4 to 95.7 | 50.0 to 93.3 |
| The run, minutes | 110.5 | 125.1 (stopped) | 100.1 | 100.3 | 97.6 |
| Workers in the judgment, most | 34 | 24 | 47 | 47 (46 in the samples) | 50 |
| Peak of the top process, GiB | 12.6 | 11.9 | 11.0 | 10.8 | 13.5 |
| Peak of all processes, GiB, sampled | 55.7 | 52.7 | 56.7 | 55.9 | 60.7 |

**Who accepted on what.** All 1,242 by the front end's reading alone, without the command's compiler. The records accept 906. For the other 336 the records differ and the outcome digest speaks: equal for 329, equal in the core for 7 (14 rows, a text that spells the namespace). The findings of the records are as they were (`Changed` 271,307, `DerivedIndeterminate` 14,208,548, the same numbers as in the eighth pass).

## (c) The build

### Our own toolchain (kiln++ at 18ee6cfd5249)

**Correction.** The first table says that the two trees are equal. They are equal as counts, but the moved clang is not correct. It crashes when LLVM's own libraries are built by `kiln++` too (second table).

Both trees were built at the same time, each in its own build folder, sharing the 64 job slots: the **unmoved** tree (the run's input) and the **moved** one (plus the edits after the move). The configuration is the run's own: `-std=gnu++23`, `-O3`, `-DNDEBUG`, libstdc++ 13. C and assembler files go to the C compiler.

**1. Clang by `kiln++`, LLVM's own libraries by g++ 13**

| | Unmoved | Moved |
|---|---|---|
| Objects of clang's libraries and tools | 980 of 980 | 980 of 980 |
| Objects of the unit tests | 266 of 266 | 266 of 266 |
| Programs and shared libraries linked | 56 of 56 | 56 of 56 |
| `bin/clang` linked; `--version`; hello in C; hello in C++ | y; y; y; y | y; y; y; y |
| Test programs built and run whole | 28 of 28 | 28 of 28 |
| Tests passed / failed | 18,214 / 1 | 18,214 / 1 |
| CPU of the compiles, minutes | 210 | 206 |
| Median / slowest object, s of CPU | 9.2 / 76 | 9.0 / 72 |
| Largest compile, MiB | 653 | 655 |
| From first to last compile, minutes | 7.6 | 7.8 |

**2. LLVM's own libraries, googletest and both TableGen programs by `kiln++` too**

| | Unmoved | Moved |
|---|---|---|
| C++ objects of LLVM's part | 1,874 of 1,875 | 1,874 of 1,875 |
| `bin/clang` linked; `--version`; hello in C | y; y; y | y; y; y |
| **hello in C++, `-O2`** | y | **n: clang crashes** |
| The same program, ten times at each of `-O1`, `-O2`, `-O3` | 0 crashes of 30 | **30 crashes of 30** |
| The same at `-O0` | 0 of 10 | 0 of 10 |
| **Tests passed / failed** | 18,214 / 1 | **18,191 / 1** |
| Test shards that crashed | 0 | **15**, with 23 tests in them, all of `ClangReplInterpreterTests` and `ClangReplInterpreterExceptionTests` |
| Moved tree, with clang's class renamed: hello in C++; tests | | 0 crashes of 40; 18,214 / 1 |
| Largest compile, MiB | 1,063 | 1,087 |

### Why the moved clang crashes

- **Two classes, one name.** `clang::LiveVariables` (`include/clang/Analysis/Analyses/LiveVariables.h`) is `llvm::LiveVariables` after the move. LLVM has had a class `llvm::LiveVariables` all along (`llvm/CodeGen/LiveVariables.h`), with other members.
- **The linker takes one destructor for both.** Clang's is a strong symbol (`T`), LLVM's is an implicit one and weak (`W`). So the linker keeps clang's and reports nothing. The crash is in `llvm::LiveVariables::~LiveVariables()`, called by LLVM's pass manager.
- **Proof.** Clang's class got the name `LiveVariables_clang`, in four files (`hand/trial/LiveVariables.patch`), and nothing else changed. The crashes are gone, and the tests give what the unmoved tree gives.
- **Why g++ 13 did not show it.** The clash is in that build too. But g++ put LLVM's destructor inline, so its libraries hold no symbol `llvm::LiveVariables::~LiveVariables()` that could be mixed up. Table 1 uses those libraries. That is luck, not correctness.

### Did a unit of the run declare LLVM's class? No.

Clang 19 listed every name that each unit declares (`declared-names.py`), in the unmoved tree. LLVM's `LiveVariables` is declared by 0 units of the run and by 397 units and headers outside it. For `Interpreter` it is 0 and 3, for `Dependence` 0 and 14. As a control, `llvm::StringRef` is declared by 1,232 units of the run. Three of the run's units are generated driver files, which the script counts with the others; the dependency files of the builds say the same for them: no object of clang read one of the three headers. So this is the limit that the tool states (no collision *within the database*) and not a defect.

**The remedy, in the small** (`small/`): two classes `LiveVariables` in two namespaces.

| The run's units | Result |
|---|---|
| only the file with the class that moves | publishes, and the clash is there |
| the same and one unit that only has `#include "dep.h"` | refuses: one item, `collision/declaration`, with the step `rename legacy::LiveVariables LiveVariables_legacy class` |

### All names of this kind

`analysis/same-names/names.md` lists the 78 names that are declared both in `clang` and in `llvm`:

| What it is in clang | How many | A clash? |
|---|---|---|
| a class of its own | **3**, and 5 members of them | **yes** |
| a using-declaration of LLVM's own name | 28 | no, the same thing |
| a namespace | 19 | no, namespaces merge; no class is in both |
| a template parameter | 2 | no |
| functions and operators | 21 | no: see below |

| Class | LLVM's | A unit of the run reads LLVM's | The run listed it | Symbols: clang's; LLVM's |
|---|---|---|---|---|
| `LiveVariables` | `llvm/CodeGen/LiveVariables.h` | n | n | destructor: strong; weak |
| `Interpreter` | `lib/ExecutionEngine/Interpreter/Interpreter.h` | n | n | destructor and vtable: strong; strong. No program here links both |
| `Dependence` | `llvm/Analysis/DependenceAnalysis.h` | n | n | none on both sides, only inline members |

- **Functions:** the symbol tables of all libraries (`same-names.py`) have 5 entries that both sides define in the moved tree only. All 5 belong to `LiveVariables` and `Interpreter`. *Reading:* the other functions of one name take a clang type as a parameter, so they are overloads. I read the plain ones in clang's headers; the function templates I did not compare.
- **Sources that this build does not compile** (other targets, tools) were searched by text for classes and enums named like one of clang's. No fourth class came up: the other hits are in an inner namespace, in an unnamed one or inside a class.

### The comparison

- Units that build unmoved and not moved: **0**. Units that build moved and not unmoved: 0.
- Units of clang that fail in both: 0.
- Tests with another result: 0 with table 1, **23 with table 2** (not run, because their shard crashed).
- The one test that fails does so everywhere, with g++ 13 too: `ASTNodeKind.Name`, from the twenty renames (see the next section).

### For the front end's team

- **`llvm/lib/Target/X86/X86RegisterInfo.cpp` does not compile with `kiln++`.** In the unmoved tree, after about 10 minutes at one core and 1 GiB, it ends with `thread 'kiln' has overflowed its stack`, at C++17, C++20 and C++23. g++ 13 needs 4 s. A profile shows the time in the constant evaluator (`kiln_oven`). The full command line is in `analysis/kiln-build/command-X86RegisterInfo.txt`. In the moved tree I stopped it after 7 minutes. Both trees got the object of g++ 13 instead.
- `AArch64RegisterInfo.cpp` compiles, but takes 132 s of CPU. The next slowest takes 70.
- **69 files of LLVM's own are not valid C++23**, and `kiln++` rejects them in both trees. Clang 19 rejects all 69 too; g++ 13 rejects 67 and accepts `ELFObjcopy.cpp` and `ELFObject.cpp`. All were compiled at C++20, and there `kiln++` takes them. So these are no findings.

### How it was built

The two folders were configured for g++ 13 and filled by it. Then the compile and link rules were pointed at `kiln-cxx.py`, the objects and libraries were deleted, and `make` built them again (`kiln-build.sh` for clang, `kiln-llvm.sh` for the rest, `kiln-std20.py` for the 69 files). `-fno-lifetime-dse`, which only g++ knows, is left out, as in the run's database. Each call had at most 8 GB of address space. 131 objects of clang in table 2 are those of table 1, also by `kiln++`. Both builds of LLVM's part together held at most 13.2 GiB (sampled, without file cache), in the part before the X86 file.

A mistake of mine, not a finding: the first links failed in both trees, because the script called the driver as `kiln` and not as `kiln++`, and that does not link the C++ library. With the right name all links were made; no object was affected.

### Cross-toolchain (g++ 13)

The moved tree, `-DNDEBUG`, `-O3`, `-std=c++23`, 64 job slots. Not the gate; a second opinion. **It passes, and still has the two classes `llvm::LiveVariables`** (see above).

| Step | Result |
|---|---|
| The patch | `git apply --check` on a copy: exit 0; applied: exit 0. 2,118 files, 5 of them generated, 5,970 lines changed. It has no `a/` and `b/` before its paths: `-p0` |
| (i) Objects of clang's libraries and tools | 980 of 980 built, 0 failed. `tools/clang/all` makes 967; the other 13 come with `clang-tblgen` (1), with the unit tests (2) and by their own rules (10: fuzzers and examples) |
| (ii) `bin/clang` | linked; undefined symbols 0, symbols defined twice 0 |
| (iii) `clang --version`, hello in C, hello in C++ | exit 0, each |
| (iv) Unit tests | 266 of 266 objects built; 28 of 28 programs built and run whole; 18,214 passed, 1 failed, 10 skip themselves |
| Time | `tools/clang/all` 2.8 minutes, the unit tests 1.7 minutes |

- **The failing test fails on the unmoved tree too:** `ASTNodeKind.Name` in `ASTTests`. It is from the twenty renames: the test expects the text of its macro, `"Type_clang"`, and the table in `ASTTypeTraits.cpp` still says `"Type"`. A `rename` does not change such a string.
- **Breakages that only g++ shows: none.** No unit was rejected, so there is none to parse again.
- **Hand edits after the move: 1 line needed**, `utils/TableGen/RISCVVEmitter.cpp:31`, in a file without a command in the run's database. Another 13 lines, in the texts that the generators write, are needed as soon as a generated file is written again. All 14 are in `hand/after/` and in `HAND-EDITS.md`.
- **The generators against the moved files**, with the 5 lines of `hand/after/0001`: 90 commands, 76 write the same file, 8 write a file that is not in the tree, 6 differ. Three differ because a `.td` file holds the old name, one in a comment, and two differed before the move too (the renames). With all 14 lines `make` ran 88 of them by itself, and clang built and passed the hello programs again.
- LLVM's own libraries are from before the move: 67 of their objects do not compile with g++ 13 at C++23 and were compiled at C++20. No object of clang needed that.

## (d) The list

None: the run published. Open places in `unpublished.slots`: none. The eighth pass had 2,173 in `Opcodes.inc`; `hand/0019` closed them all.

## (e) The second judgment

It did not run. The first was enough.

## (f) Time and memory by step

| Step | From minute | Wall, s | CPU s a unit | Workers at once | Top process at its end, MiB | Eighth: from minute | Eighth: wall, s | Eighth: CPU s a unit | Wall / eighth |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 640 | 31.5 | 64 | 33 | 0.0 | 645 | 31.9 | 0.99 |
| survey, read | 10.7 | 56 | - | - | 647 | 10.8 | 56 | - | 1.00 |
| survey, placements: discover | 11.6 | 171 | 8.4 | 64 | 958 | 11.7 | 172 | 8.5 | 0.99 |
| survey, placements: check | 14.5 | 165 | 8.2 | 64 | 1053 | 14.6 | 176 | 8.7 | 0.94 |
| survey, placements: rediscover | 17.2 | 27 | 7.1 | 64 | 1061 | 17.5 | 27 | 7.1 | 1.00 |
| survey, with placements | 17.7 | 551 | 26.7 | 64 | 1066 | 17.9 | 556 | 26.9 | 0.99 |
| fold 1 | 26.9 | 23 | - | - | 1315 | 27.2 | 24 | - | 0.96 |
| plan, placements: discover | 27.3 | 230 | 11.4 | 64 | 1315 | 27.6 | 228 | 11.3 | 1.01 |
| plan 1 | 31.1 | 646 | 31.6 | 64 | 1328 | 31.4 | 646 | 31.7 | 1.00 |
| plan 1, read | 41.9 | 36 | - | - | 2810 | 42.2 | 36 | - | 1.00 |
| reduce 1 | 42.5 | 35 | - | 63 | 3929 | 42.8 | 35 | - | 1.00 |
| plain map | 43.1 | 384 | 19.0 | 64 | 3929 | 43.4 | 393 | 19.5 | 0.98 |
| plain map, read 1 | 49.5 | 2 | - | - | 4051 | 49.9 | 2 | - | 1.00 |
| image 1 | 49.5 | 30 | - | - | 7113 | 49.9 | 30 | - | 1.00 |
| judgment 1 | 50.0 | 2600 | 88.5 | 50 | 7114 | 50.4 | 2716 | 85.9 | 0.96 |
| judgment 1, read | 93.3 | 156 | - | - | 8708 | 95.7 | 154 | - | 1.01 |
| compiled comparison 1 | 95.9 | 55 | - | - | 7618 | 98.3 | 58 | - | 0.95 |
| list 1 | 96.8 | 32 | - | - | 9488 | 99.2 | 49 | - | 0.65 |
| publication | 97.4 | 15 | - | - | 6671 | 100.0 | 16 | - | 0.94 |

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 39.2 | 40 | 2.1 | 50.3 |
| 2 to 4 | 40.8 | 44 | 3.2 | 60.7 |
| 4 to 6 | 38.3 | 39 | 2.8 | 56.3 |
| 6 to 8 | 41.8 | 45 | 3.0 | 53.5 |
| 8 to 10 | 42.4 | 45 | 2.7 | 56.0 |
| 10 to 12 | 42.6 | 45 | 2.9 | 56.3 |
| 12 to 14 | 44.2 | 46 | 3.2 | 57.0 |
| 14 to 16 | 45.0 | 49 | 3.0 | 55.2 |
| 16 to 18 | 45.2 | 47 | 3.3 | 58.5 |
| 18 to 20 | 44.8 | 48 | 3.2 | 58.4 |
| 20 to 22 | 42.5 | 48 | 2.8 | 56.2 |
| 22 to 24 | 46.9 | 49 | 2.7 | 56.8 |
| 24 to 26 | 45.3 | 48 | 2.5 | 56.0 |
| 26 to 28 | 46.2 | 49 | 2.7 | 57.0 |
| 28 to 30 | 43.9 | 46 | 2.9 | 56.9 |
| 30 to 32 | 44.2 | 47 | 2.9 | 56.1 |
| 32 to 34 | 44.0 | 46 | 2.7 | 56.9 |
| 34 to 36 | 45.4 | 48 | 2.7 | 58.5 |
| 36 to 38 | 47.6 | 49 | 2.5 | 56.9 |
| 38 to 40 | 48.8 | 50 | 2.6 | 54.4 |
| 40 to 42 | 33.8 | 41 | 3.1 | 55.1 |
| 42 to 44 | 6.0 | 15 | 2.5 | 31.1 |

- **The run took 97.6 minutes** (100.3 in the eighth pass). The judgment was 4% shorter, although a judged reader cost 88.5 s of CPU (85.9 s then): more workers ran, 42.3 in the mean and 50 at most (47 then).
- **878 starts of the judgment waited for the memory budget**, 2,461 s in all (876 and 2,571 s then); 14 starts of the plain map, 16 s.
- **The learned estimate changed nothing here.** Each start was given 3.25 times the plain map's peak (3.5 then), which is the constant 2.60 and a quarter. The constant is also the ceiling of what the tool learns (`verify_ratio.rs`), and the log says `verify estimate: 2.60 times the map's peak after 32 jobs (was 2.60)`. Measured: median 3.07, 90th percentile 3.30, 99th 3.43, largest 3.49. So most units need more than 2.60, and more than one in ten needs more than the 3.25 it was given. All processes together still held at most 60.7 of the 88 GiB (sampled).
- **The top process reached 13.5 GiB**, in the publication. In the eighth pass, which did not publish, it was 10.8.
- During minutes 1 to 3 of the survey a small trial of the build scripts ran beside it. The survey still took as long as then.
- The store is 47 GiB at the end.

## Limits

- **A clash with a name that no unit of the database declares is not found.** This pass has three (section (c)).
- **Code that no command of the database compiles is not moved**, by a standing ruling out of scope. One probe: of six units that have such code behind `NDEBUG`, five do not parse in the moved tree with assertions on, and all six do in the unmoved one (for example `lib/CodeGen/CGBuiltin.cpp:21861`, `clang::RISCV::` in an `assert`).

## (g) What was not measured

- `slip parse` over every command of the two databases: begun and dropped for the build with our own toolchain.
- clang's own lit tests (`check-clang`), with any compiler. Only its unit tests and two hello programs ran.
- Any spread of the run: one run.
- Whether the learned estimate of the judgment would hold with less memory.
- Names that only LLVM sources outside this build's configuration declare (other targets, for example) were searched by text, and only for classes and enums; functions and variables there were not.
- Whether `Interpreter` or `Dependence` can do harm in some program. No program of this build links LLVM's `Interpreter` library.
- The remedy on clang itself: the small run on three real units showed nothing, because with so few units every name stays.
- What in `X86RegisterInfo.cpp` makes `kiln++` overflow its stack.

## Files

| Path | What it is |
|---|---|
| `HAND-EDITS.md`, `hand/` | the 19 hand edits of the run |
| `hand/after/` | the edits after the move |
| `hand/trial/` | the rename that cures the crash; not an edit of the run |
| `analysis/` | the run's tables in full; `analysis/gxx-build/`, `analysis/kiln-build/` the builds; `analysis/same-names/` the names that clash |
| `tree.sh`, `parse-edited.sh`, `run.sh`, `collect.sh` | the source, the run, its tables |
| `llvm-libs.sh`, `build.sh`, `built.py`, `hello.sh`, `regen.py`, `tests.sh`, `run-tests.py` | the build with g++ 13 |
| `twin.sh`, `kiln-build.sh`, `kiln-llvm.sh`, `kiln-std20.py`, `kiln-cxx.py`, `compare-trees.py` | the unmoved copy, the builds with `kiln++` and their comparison |
| `declared-names.py`, `same-names.py` | the names that clang and LLVM share |
| `small/`, `remedy.sh` | the clash in a small example; the same on three real units |
| `both-trees.sh` | for objects that g++ rejects: not needed, never run |
