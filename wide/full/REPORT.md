top process, one pass over clang, 3b622cbc1620 + unreviewed bf2e8ad08a52, dc7f00c5fbfb, 937351a1f66f, 1b58166e137c: units 1,224 of 1,243; closed over clang y; cut at phase plan step 1 (205 of 1,224 units planned) after 158 min (first plan round ended n, expected so from minute 32 by the units per minute; a judgment ended n); top process memory GiB at the end of each phase: survey 0.03; survey placements discover 0.7, check 0.8, rediscover 4.1; qualified survey 4.1; plan 1 placements discover 8.4, check 8.9, rediscover 9.2; plan step (cut) 9.2, peak 9.2 (MiB per unit 7.7); alone, s by stretch: start 1.6; after survey 32.6; after its discover 0.5, check 3.0, rediscover 20.5; after qualified survey 112.3; after plan discover 0.7, check 0.4, rediscover 3.8; all 175.3; against 150 / 192 units: the step that grew most: after the qualified survey (reads the waived findings twice, folds), 125 x for 6.4 x the units of 192 (another section, empty destination; no seconds exist for 150, there memory 14 x for 8.2 x the units); function carrying it: slip_cli::migrate_run::placement::Report::validate_plan 46 %; workers at once 64, largest worker GiB 1.5, machine peak GiB 67.1; CPU s per unit by phase: survey 32.2, its placements 17.6, qualified survey 107.8, plan placements 94.9, plan step 135.6 (first 205 units); at 7,600 units by these points: memory about 57 to 74 GiB, alone about 0.3 to 0.4 hours, both without plan reading and judgments; real time used: 2:58 of 3:15

**The first plan round did not end, and this run could not have reached it.** It was stopped as planned, at minute 158 inside plan step 1, when 205 of the 1,224 units had their plan. By the units per minute this was to be expected from minute 32 on; the run went on without a restart. Not the top process held it up but a few slow units: see "What held the run up". So everything below is about the pass up to the plan step. The end of the plan step, the reading of the plans, the images and the judgments are not measured here; `wide/top` of `probes/wide-top` has them for up to 384 units of another section.

**The top process costs little time up to here; its memory is the problem.** It was alone for 2.9 of 158 minutes. Its memory made two jumps, both within seconds, each from a table over all units: 3.2 GiB when it read back the answers of the survey's placement check, and 4 GiB when it copied the table of waived findings.

## Labels of every figure

x86_64 (AMD EPYC 9555P 64-Core Processor), 64 CPUs, container of 109 GiB; `-std=gnu++23`; GCC 13 with its libstdc++ 13; sources LLVM and clang 19.1.7; `clang` -> `llvm`, destination **full**; closed world; `--judged-control --outcome-digest only`, no `--memory` and no worker count; tool = `3b622cbc1620` (`main`) + unreviewed `bf2e8ad08a52` (PR 620), `dc7f00c5fbfb` (PR 618), `937351a1f66f` (PR 619), `1b58166e137c` (PR 616), called "the tool" below; its front end `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`; profile `release` with `CARGO_PROFILE_RELEASE_DEBUG=1`. One run, nothing else on the machine except short checks of mine. The merge of PR 619 had two conflicts, both in prose (`spec/migrate.md` and a doc comment); both texts were kept.

The older figures beside these have other labels, and that matters for each comparison:

| Called | Units | What differs |
|---|---|---|
| 150 | first 150 of `clang-analysis` | 8 CPUs, only that section owned, tool `0ef546038229`; memory once a minute; seconds alone were never measured |
| 48 / 96 / 192 | of `llvm-support` (`wide/top`) | 8 CPUs, `llvm` -> `mason`, destination **empty**, tool `98a38d5286b6` |
| 16 / 48 clang | of `clang-analysis` (`wide/profile`) | 8 CPUs, only that section owned, tool `8df2bd273`; destination full |

## The run

- **Database and ownership.** The four clang sections (309, 305, 311 and 318 units) are joined into one database of 1,243 entries (`join.py`). Owned is the union of the sections' owned paths, 189 paths; the options are those of `pass.sh` (`run.sh`).
- **1,224 units of the 1,243 entries.** The front end refuses 18 units, and one such unit ends a run (see (d)). They were found by `slip parse` over all 1,243 before the run and left out: 8 of `clang/tools/libclang`, 4 of `clang/lib/Interpreter`, 1 of `clang/tools/clang-repl`, 2 of `clang/unittests/Interpreter`, 2 of `clang/tools/clang-fuzzer`, `clang/lib/AST/ParentMapContext.cpp`.
  That leaves 1,225 entries. `DummyClangFuzzer.cpp` has two of them that are the same to the tool, so the phases have **1,224 units**.
- **Closed over clang: yes.** `g++-13 -M` over all 3,945 units of the stand-in: none of the 2,702 units outside the four sections has an owned file among its inputs. 13 headers of clang are read inside and owned by no section, all of them `clang/include/clang-c/*.h`; the run treats them as read-only.
- **Workers.** Slip chose 64 at once. The largest had 1.5 GiB (`CodeGenAction.cpp` in the survey, `SourceCodeTest.cpp` in the qualified survey, and one in the plan step), all together 56 GiB at most, the container 67.1 GiB at most (both in the plan step).

| Worker phase | Units | From minute | Wall, s | CPU s a unit | the same at 150 | Units a minute | Largest worker, MiB | All workers, GiB |
|---|---|---|---|---|---|---|---|---|
| survey | 1,224 | 0.0 | 644 | 32.2 | 29.1 | 114 | 1,465 | 43.8 |
| survey placements: discover | 1,224 | 11.3 | 168 | 8.4 | 16.0, all three | 436 | 709 | 16.7 |
| survey placements: check | 1,224 | 14.1 | 164 | 8.2 | | 448 | 472 | 15.1 |
| survey placements: rediscover | 174 | 16.9 | 26 | 7.1 | | 399 | 458 | 11.5 |
| qualified survey | 1,224 | 17.7 | 2,407 | **107.8** | 30.6 | 31 | 1,532 | 51.0 |
| plan 1 placements: discover | 1,224 | 59.7 | 3,034 | **78.5** | 49.5 | 24 (48 in the first 25 minutes) | 1,053 | 42.3 |
| plan 1 placements: check | 1,224 | 110.2 | 162 | 8.1 | 8.1, both | 453 | 807 | 16.4 |
| plan 1 placements: rediscover | 283 | 112.9 | 1,920 | 35.7 | | 9 | 790 | 21.5 |
| plan step 1, **cut** | 205 of 1,224 | 145.0 | 783 | 135.6 (the 205) | 179.2 | 16 | 1,492 | 56.3 |

"CPU s a unit" is over the finished units of the phase. The 205 units of the plan step are light ones: in the qualified survey they took 48.1 s each, where all units took 107.8 s. In that proportion the plan step needs about 300 s a unit, which is about 1.6 hours for all of them here, and the first plan round would have ended after about four hours. `slip parse` over the same units took 16.6 s a unit on this machine, and the survey of the 150 took 16.9 s, so CPU seconds of the two can be compared.

### What held the run up

- **Few units, long.** After 25 minutes plan discover had 1,208 of 1,224 units. The last 16 took 25 minutes more, with 16 to 1 of 64 workers busy. The slowest: `clang/tools/libclang/CIndexHigh.cpp` 2,532 s of CPU, `InterpreterTest.cpp`, `CodeCompletionTest.cpp` and `IncrementalProcessingTest.cpp` of `clang/unittests/Interpreter` about 2,000 s each, `InterpreterExtensionsTest.cpp` 1,773 s. The mean is 78.5 s.
- **Then the same again.** Plan rediscover runs discover from the beginning for the units whose names did not all close: 283 here. 264 of them were done after one minute. `CIndexHigh.cpp` is one of the others: 1,909 s the second time. For the last 24 of the 32 minutes of this phase it was the only unit, and 63 of 64 workers had nothing to do.
- Which function these units spend their time in was not measured. In `wide/profile` it was the linkage search (`s2_linkage::find_culprits`) for the units that were as slow.

## (a) The top process by phase

Memory is the resident size at the end of the phase. "Alone" is the stretch **after** the phase, until workers run again. The top process has one thread that works; the other threads only wait for workers.

| Phase | What the top process does in it, and in the stretch after it | Alone after it, s | Memory at its end -> before the next phase, MiB | 150: memory, MiB | 48 / 96 / 192: alone, s; memory, MiB | 16 / 48 clang: alone, s |
|---|---|---|---|---|---|---|
| start | reads the database, hashes its own file | 1.6 | 28 | - | 0.9 / 1.0 / 1.0 | - |
| survey | after it: opens every shard, `Survey::observe` and `Entities::observe` read each fact once | **32.6** | 27 -> 536 | 14 to 16 | 0.3 / 0.5 / 1.2; 21 / 15 / 23 | 0.8 / 2.0 |
| survey placements: discover | after it: reads all evidence, collects the cuts | 0.5 | 696 -> 837 | 164 | not listed | - |
| survey placements: check | after it: reads each unit's answer for **every** cut | 3.0 | 841 -> **4,149** | 164 | not listed | - |
| survey placements: rediscover | after it: `close_observed`, every cut against every unit | **20.5** | 4,162 -> 4,170 | 164 | not listed | - |
| qualified survey | after it: `validate_plan` and `write_plan_hazards` (each reads all waived findings), the fold, the basis | **112.3** | 4,168 -> **8,585** | 164 | 0.2 / 0.4 / 0.9; 48 / 67 / 126 | 1.0 / 2.0 |
| plan 1 placements: discover | after it: as above | 0.7 | 8,571 -> 8,757 | 608 | not listed | - |
| plan 1 placements: check | after it: as above | 0.4 | 9,159 -> 9,359 | 608 | not listed | - |
| plan 1 placements: rediscover | after it: `close_observed` for plan 1, 1,286 cuts | 3.8 | 9,400 -> 9,430 | 608 | not listed | - |
| plan step 1 (cut) | while it runs: reads and checks each unit's shard | not reached | 9,431 | 608, then 1,641 after it | 1.1 / 2.1 / 5.1; 248 / 362 / 727 | 1.3 / - |
| all | | 175.3 | peak 9,444 | peak 1,733 | 65.8 at 192 with all judgments; 2,369 | |

**While the workers run**, the top process uses 0.3 to 5 % of one core up to the plan step, and it is not what the workers wait for. In the plan step it is 10 %: 80 s of CPU for 205 finished units. Two thirds of that is `slip_exec::pool::Coordinator::check_shard`, about 0.26 s for each shard. A plan shard has 4.0 MiB on average (0.19 MiB in the surveys), and the function decodes it twice. `slip_exec::process::Child::sample`, which reads the memory of 64 workers again and again, is 30 %. After the plan step the top process has to read all these shards once more, alone, about 5 GiB for 1,224 units, and then runs `validate_plan` again: the 199 units that had written waived findings by then had left 3.0 GB of them.

What grew against the smaller runs:

- **The stretch after the qualified survey grew most**: 0.9 s at 192 units, 112.3 s here, **125 times for 6.4 times the units**; against the 48 units of clang 56 times for 25.5 times the units. The number of units is only a part of that. In the older runs one section was owned, here all of clang is, so a unit has far more cuts; and the 192 units moved into an empty destination. With one run I cannot separate the two. The fold is 30 s of the 112 s, and it did not grow faster than the units against the 48 of clang.
- **The survey's shards**: 32.6 s against 2.0 s at 48 units of clang, 16 times for 25.5 times. In proportion or less. The 27 times against the 192 of `llvm-support` come from bigger units.
- **Memory** before plan discover: 8.4 GiB against 608 MiB at 150, 14 times for 8.2 times the units.

**At 7,600 units**, from these points and only up to the plan step: memory about 57 GiB in proportion to the units. By the growth of the check's answers (n^1.72, see (c)) that one table alone is about 74 GiB. The time alone is about 0.3 hours in proportion, 0.4 hours with `close_observed` growing like that table. The judgments come on top; `wide/top` puts them at 1.1 to 6.6 hours.

## (b) The functions while it works alone

3,503 samples, 20 a second, all stretches alone together. Inclusive; `main`, its closure, the library's own functions, and functions that only pass on to one in the list are left out.

| % | Function | In which stretch |
|---|---|---|
| 29.7 | `slip_cli::migrate_run::placement::Report::validate_plan` | after the qualified survey |
| 22.4 | `slip_cli::migrate_run::placement::read_hazards` | the same, called by the first and the fifth |
| 17.0 | `slip_reduce::fold::fold` | the same |
| 16.4 | `slip_cli::migrate_run::placement::Report::prepare` | between the placement phases |
| 15.8 | `slip_cli::migrate_run::placement::Report::write_plan_hazards` | after the qualified survey |
| 14.7 | `slip_model::hash::Hasher::update` | all; every blob read is hashed again |
| 12.2 | `slip_cli::migrate_run::placement::Report::close_observed` | after rediscover, called by `prepare` |
| 10.6 | `slip_exec::store::Store::read_blob` | after the survey, and in the fold |
| 9.2 | `slip_cli::migrate_run::blame::Survey::observe` | after the survey |
| 8.8 | `slip_model::migrate::FactBlob::from_bytes` | after the survey, and in the fold |

By their own time: `BTreeMap::insert` 31 %, hashing 14 %, the kernel (reading files) 9 %, the search in a `BTreeMap` 9 % (nearly all of it in `close_observed`), `malloc` and `free` 13 %.

In the 112 s alone, the first of these is 46 %, `write_plan_hazards` 25 % and the fold 27 %. In order, with the memory at the end of each part (`within.py`):

| Seconds | What | Read | Memory, MiB |
|---|---|---|---|
| 0 to 47 | `validate_plan`: `read_hazards` of each unit, added to `plan_hazards` | 10.4 GiB | 4,168 -> 4,403 |
| 47 to 53 | `validate_plan`: copies `plan_hazards` into `hazards` | 0 | -> **8,394** |
| 53 to 80 | `write_plan_hazards`: `read_hazards` of each unit again, writes 2.1 GiB of text | 9.4 GiB | 8,435 |
| 80 to 112 | the fold | 4.0 GiB | 8,576 |

That the first part shows almost no growth does not mean that it needs no memory: it fills the 3.2 GiB that the check's answers had left free.

## (c) Why it grows, by reading the code

Two tables in `crates/slip_cli/src/migrate_run/placement.rs` have a row for each pair of things that both grow.

**1. The waived findings** (the stretch that grew most). Each unit writes for each of its waived findings the key of **every** cut that carries it, 32 bytes each. The qualified survey left 11.3 GB of these files in 975 of the units. In the largest one, 87 MB, 3,397 findings list 2.5 million keys, but only 988 different ones: 93 % of the file is keys. `total_plan_hazards` joins them into one table over the run, 174,002 findings with 353 cuts each on average, 61.5 million keys, about 4 GiB in `BTreeSet`s. Then it copies the whole table into the total over the plan rounds, `hazards`, which is the same table after the first round. `write_plan_hazards` reads and decodes all the files a second time for the list of instances.

*The smallest change:* keep the number of cuts of a finding instead of their keys in the total over the rounds (or move the first round's table into it instead of copying it), which takes away about 4 GiB. And write the instances to the list in the same pass over the files that makes the totals, which takes away most of the 28 s of `write_plan_hazards`.

**2. The answers of the check.** `Pass::Check` asks every unit about every cut that any unit proposed, and `prepare` keeps all answers of all units in memory (`checked`) until everything is closed; `close_observed` then looks up each cut in each unit, in one thread. Here that is 9,470 cuts x 1,224 units = 11.6 million answers of about 300 bytes. **97.5 % of them say only that the unit does not read the file of the cut** (counted over all of them; 73 % of the 1.6 million in plan 1). From the evidence of the run, for random sets of its units (`growth.py`, three sets of each size):

| Units | 48 | 96 | 150 | 192 | 384 | 768 | 1,224 |
|---|---|---|---|---|---|---|---|
| cuts asked, survey | 1,884 | 2,388 | 2,056 | 2,505 | 3,976 | 7,486 | 9,470 |
| units x cuts, thousands | 90 | 229 | 308 | 481 | 1,527 | 5,750 | 11,591 |
| cuts asked, plan 1 | 982 | 1,025 | 1,083 | 1,133 | 1,197 | 1,267 | 1,286 |

So the table grows with n^1.72 between 192 and 1,224 units (n^1.50 from 48). All of these sets come from a run that owned all of clang.

*The smallest change:* do not store an answer "not read" but only the number of cuts that were asked, and let a missing answer in a complete file mean it; `close_observed` then walks over the units that read the file. That takes away about 97 % of this table, and most of its search.

I changed nothing and measured neither change.

## (d) Defects of the tool that the run met

- Survey, `clang/lib/Interpreter/Interpreter.cpp` (a first try with 64 units): `diagnosed: ... unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'llvm::orc::LLJITBuilder'`; the run ended with `fold_error`, and the placement assumptions went off (`1 failed`). GCC 13 accepts the file (`-fsyntax-only`). With PR 619 in the tool a unit that the front end refuses still ends the run in this way.
- The same refusal, by `slip parse`, in 15 more units: `sizeof` of an incomplete type behind `std::unique_ptr` (`llvm::orc::LLJITBuilder`, `clang::CXDiagnosticImpl`, `clang::ParentMapContext::ParentMap`). GCC 13 accepts all of them.
- Not a defect of the tool: `ClangFuzzer.cpp` and `ClangObjectiveCFuzzer.cpp` of `clang/tools/clang-fuzzer` are refused with `unknown type name 'uint8_t'`, and GCC 13 refuses them for the same reason.
- Plan discover, `CIndexHigh.cpp` and four units of `clang/unittests/Interpreter`: 1,773 to 2,532 s of CPU each, 23 to 32 times the mean; no message. Plan rediscover does `CIndexHigh.cpp` again from the beginning.
- Qualified survey: 11.3 GB of temporary files with waived findings, and `placement-hazards.0` of 2.2 GB stays in the store; no message.
- No crash, no hang and no worker killed for memory in the run. At the stop (SIGINT) the tool ended its 64 workers itself, exit 130, and nothing was left running.

## (e) Not done

- The end of the first plan round, and with it the reading of the plans, the images, the judgments and a second plan round.
- A second run at another size with all of clang owned. Only that would separate the number of units from the size of the owned part.
- The memory was not looked at with a heap profiler. Which table it belongs to is from its value each second beside the function that ran.
- The slow units were not profiled: the recording of the top process used up the locked memory that `perf` may have here.
- The seconds alone at 150 units are missing in the older report, so that comparison is of memory only.

## Files

`join.py` (the joined database, the ownership, the closure check), `run.sh` (the run), `watch-full.py` (samples, `perf`, the stop), `evidence.py` (sizes of the temporary evidence), `progress.py` (units per minute while it runs), `tables.py`, `steps.py`, `within.py`, `growth.py`, `slowest.py` (the tables above). The store, the samples and the recording stay on the machine.
