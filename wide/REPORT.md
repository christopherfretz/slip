# The wide stand-in, step 0: report

wide database: 3,945 units (LLVM 2,702, clang 1,243); sections: 11 (clang 4, LLVM 7), largest 459 units; set-up on this machine: 6.7 minutes, 2.3 GiB; headers missing after item 3: 0 units; section run `clang-analysis`, 150 units: ended exit 143, stopped by hand after 121 minutes in its second plan round, before any judgment, survey 5.4 minutes, whole pass 121.1 minutes (not finished), CPU 16.2 hours, coordinating process peak 1.69 GiB, largest worker 1.04 GiB; units that did not parse: 0; plan gaps: not known; readers accepted / refused: none judged; list items by class: no list.

## Not done

- **No list.** The section run was stopped before its first judgment. No reader was judged and nothing is in `rounds/`; plan gaps and refused readers are therefore not known. It was stopped because the second plan round could not end in the time left, and verify comes after it.
- Only the first 150 of the section's 305 units ran, by name order: all 51 of `lib/Analysis`, 1 of `lib/CrossTU`, 9 of `lib/Index`, 1 of `lib/IndexSerialization`, 88 of `lib/StaticAnalyzer/Checkers`, up to `PointerSortingChecker.cpp`.
- What in the plan makes the slow phase slow was narrowed down, not found (see "Speed").
- `sections.json` is not on the branch: the leak check has false hits on three LLVM file names in it. `sections.py` writes it again.

## Labels

x86_64 (AMD EPYC 9555P, 8 CPUs, 12 GiB container); `-std=gnu++23`; GCC 13; the front end reads libstdc++ 13 (`front_end_reads<13, 20250514>`); clang level 22 (no command names another); closed world over the section; destination full (`clang` -> `llvm`); tool `0ef546038229e8e0a247269e1111afa6e89a49c4`, front end `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`; procedure `probes/onboarding` at `30047f73e9ff3741fb3a5d85379266ad29ff739d`.

A section run is closed world over ITS database: it is a DISCOVERY run (parse failures, plan gaps, refused readers), never a proof that the tree builds.

## Set-up

- `make-wide.sh` from an empty root, one command and no hand step: 6 minutes 41 s; copy 45 s, configure 11 s, generate 266 s, database 1 s, header check 77 s. 0 of 3,945 units miss a header.
- The section run used a root made earlier, by the script before it knew two generated files (`AttrDocTable.inc`, `OpenCLBuiltins.inc`) and then completed. The two databases are equal but for the root's path.
- Nothing but the TableGen tools and the four libraries they link is compiled.
- `three-headers.patch` of `probes/closure-run-3` is still needed, and the script applies it. Without it the front end refuses all five units tried (`invalid application of 'sizeof' to an incomplete type`, for `llvm::ForeachLoop`, `llvm::MemoryBuffer`, `llvm::DelimitedScope`); `g++-13 -fsyntax-only` accepts all five.
- Left out of the database: 29 C or assembler files, 96 sources of the TableGen tools, 3 of googletest. In it: 23 main files of tools that the configuration writes.

## Sections

| Section | From | To | Destination | Units | Owned paths | Owned files |
|---|---|---|---|---|---|---|
| `clang-ast-sema` | `clang` | `llvm` | full | 309 | 32 | 793 |
| `clang-analysis` | `clang` | `llvm` | full | 305 | 26 | 471 |
| `clang-codegen-driver` | `clang` | `llvm` | full | 311 | 67 | 543 |
| `clang-tooling` | `clang` | `llvm` | full | 318 | 64 | 535 |
| `llvm-support` | `llvm` | `mason` | empty | 459 | 98 | 911 |
| `llvm-ir-analysis` | `llvm` | `mason` | empty | 384 | 92 | 802 |
| `llvm-transforms` | `llvm` | `mason` | empty | 418 | 40 | 776 |
| `llvm-codegen` | `llvm` | `mason` | empty | 372 | 33 | 671 |
| `llvm-target-mc` | `llvm` | `mason` | empty | 360 | 29 | 2262 |
| `llvm-debuginfo` | `llvm` | `mason` | empty | 318 | 42 | 685 |
| `llvm-object-jit` | `llvm` | `mason` | empty | 391 | 78 | 767 |

## Speed

"Per unit" is CPU time. The phases are the tool's own run records, in order.

| Phase | Units | Wall, s | CPU per unit, s | Units per minute | Units per minute and CPU |
|---|---|---|---|---|---|
| survey (Part A, `slip parse`) | 150 | 327 | 16.9 | 27.6 | 3.4 |
| facts of the source | 150 | 561 | 29.1 | 16.0 | 2.0 |
| placements: discover, check, 1 unit again | 150, 150, 1 | 315 | 16.0 | | |
| facts again, with those placements | 150 | 592 | 30.6 | 15.2 | 1.9 |
| **plan round 1**: placements: discover | 150 | 960 | 49.5 | 9.4 | 1.2 |
| check, 2 units again | 150, 2 | 199 | 8.1 | | |
| **the plan itself** | 150 | **3,474** | **179.2** | **2.6** | **0.3** |
| map of the unedited tree, for verify to compare with | 150 | 376 | 19.2 | 24.0 | 3.0 |
| **plan round 2**: placements: discover | 150 | 748 | 37.1 | 12.0 | 1.5 |
| check | cut off | | | | |

Per judgment: no judgment ended, so there is no figure. The first plan round took 77 minutes.

**Where the time goes.** In every phase over all units the 8 CPUs were 93 to 97 % busy with workers. So the pass did not wait for memory, disk or a job slot, and it never reached verify or its digest. The plan map alone took 58 of the 121 minutes.

**The plan map is slow only for some units.** Compared with the first map of the same unit's source, for the 149 units that need more than 1 s there:

| Units | Number | Which |
|---|---|---|
| more than 3 times slower | 91 | all 88 of `lib/StaticAnalyzer/Checkers` (median 8.3, largest 12.1 times) and 3 analyzer plugins under `lib/Analysis/plugins` |
| less than 1.5 times | 55 | nearly all of `lib/Analysis`, `lib/Index`, `lib/IndexSerialization` |
| between | 3 | |

The slowest is `MallocChecker.cpp`: 532 s, against 44 s. What sets the 91 apart, from the counters in their records (median of the slow units, median of the others):

| Counter | Slow | Others | Correlation with the extra CPU time |
|---|---|---|---|
| reference sites to plan (`m4.rq.sites`) | 7,123 | 772 | 0.95 |
| spellings tried and rejected (`m4.rq.refused.spell_rejected`) | 872 | 0 | 0.95 |
| wraps written (`m4.w1.wraps`) | 73 | 0 | 0.96 |

By `g++-13 -M`, all 91 and none of the 55 include `clang/StaticAnalyzer/Core/PathSensitive/ProgramState.h` and the headers around it. The counters move together, so this does not say which of them costs the time.

**Why there was a second plan round.** The kept names of round 2 differ from those of round 1 in two: `clang::dataflow::UncheckedOptionalAccessDiagnoser` and `clang::dataflow::UncheckedOptionalAccessModel` were pinned (`S6 pin`). For these two names all 150 units are planned again. With a plan round of over an hour, the number of plan rounds decides how long a section takes.

**Beside the reference.** The reference pass has 104 units and takes about 13 minutes in all on 8 CPUs, which is at most 60 s of CPU per unit. These 150 had used 372 s each when stopped. The cost is per unit and not from the number of units: the survey, which plans nothing, already needs 17 s per unit here. The reference's phases were not measured again, so its share per phase is not compared.

## What the first plan round shows

No verdicts, only the plan as the store holds it, for 150 units:

- 707,388 reference sites; 4,660 namespace openings met, 2,961 renamed, 127 refused (sums over units, so one place in a header counts once for each unit that reads it).
- The totals line of the second plan says `movers=1244 stayers=298`. In its list of reasons to stay, the largest group after plain dependencies (`S1`, 124,156 rows) is `adl_reach_lost` with 450 rows (426 names); 397 of them are the `registerXChecker` and `shouldRegisterXChecker` functions of `clang::ento`, for example `clang::ento::registerTaintPropagationChecker(clang::ento::CheckerManager &)`.
- Spellings refused at a site: `spell_rejected` 80,467, `linkage_identity` 12,506, `declarator_placement_unknown` 378, `macro_body` 236, `pasted` 87, `directive_visibility_unknown` 1.

## Memory

One sample a minute, 122 in all; no process was killed for memory.

| Minutes | Coordinating process, MiB | Largest worker in a sample, MiB |
|---|---|---|
| 0 to 9 | 14 to 16 | 940 |
| 10 to 24 | 164 | 859 |
| 25 to 102 | 608 | 944 |
| 103 to 109 | 1,641 | 693 |
| 110 to 121 | 1,716 (peak 1,733) | 678 |

- Largest worker by the tool's own record: 1,061 MiB, in the first map. Largest sum of all processes of the tool: 6.3 GiB. Largest container use: 9.3 GiB.
- The coordinating process grew by about 1.0 GiB when the first plan round ended, and it did not shrink before the stop.
- The record of the map of the unedited tree says 1,658 MiB for a worker. No sample shows a worker near that, and it is the size the coordinating process had then. Probably the kernel's peak figure is carried over from the parent when a worker is started, so `peak_rss` cannot be trusted for a worker smaller than its parent.

## Parse failures, plan gaps, refused readers

- Parse failures: none. The survey read 150 of 150 units with exit 0.
- Plan gaps: not known; the list is written at the end of the pass.
- Refused readers: not known; none was judged.

`counts.py` for the survey, whole. For the pass it had nothing to read.

```
command listed                                                   150
command excluded malformed_entry                                 0
command excluded missing_file                                    0
command excluded not_a_compile                                   0
command excluded unsupported_compiler                            0
command excluded unsupported_flag                                0
command excluded unsupported_language                            0
command taken                                                    150
shard ok                                                         150
shard diagnosed                                                  0
shard failed                                                     0
shard rejected                                                   0
job completed                                                    150
job cancelled                                                    0
job crashed                                                      0
job killed_memory                                                0
job killed_time                                                  0
census wall_ms                                                   326439
census peak_rss_mib                                              763
refused_unit total                                               0
```

## Estimate for each section

On a machine like this one, from this run's CPU time per unit: `estimate.py`. The middle figure uses the mean of the 150 units, the range their lower and upper quartile. **Verify is not in it, because it never ran.** The survey is not in it either: 11 to 17 minutes for 305 to 459 units.

| Section | Units | Hours to the first verify | Hours for each more plan round |
|---|---|---|---|
| `clang-ast-sema` | 309 | 3.6 (1.2 to 5.2) | 2.5 (0.5 to 4.0) |
| `clang-analysis` | 305 | 3.5 (1.2 to 5.2) | 2.5 (0.5 to 4.0) |
| `clang-codegen-driver` | 311 | 3.6 (1.3 to 5.3) | 2.6 (0.5 to 4.0) |
| `clang-tooling` | 318 | 3.7 (1.3 to 5.4) | 2.6 (0.5 to 4.1) |
| `llvm-support` | 459 | 5.3 (1.8 to 7.8) | 3.8 (0.7 to 5.9) |
| `llvm-ir-analysis` | 384 | 4.4 (1.5 to 6.5) | 3.2 (0.6 to 5.0) |
| `llvm-transforms` | 418 | 4.8 (1.7 to 7.1) | 3.4 (0.6 to 5.4) |
| `llvm-codegen` | 372 | 4.3 (1.5 to 6.3) | 3.1 (0.6 to 4.8) |
| `llvm-target-mc` | 360 | 4.1 (1.5 to 6.1) | 3.0 (0.5 to 4.7) |
| `llvm-debuginfo` | 318 | 3.7 (1.3 to 5.4) | 2.6 (0.5 to 4.1) |
| `llvm-object-jit` | 391 | 4.5 (1.6 to 6.6) | 3.2 (0.6 to 5.1) |

The LLVM sections have an empty destination and other code. Whether they reject as many spellings is not known, so their figures are the least certain.

## Findings on `up-front.md` and its kit

1. `counts.py` does not know what this tool adds: class `plan`, kind `unit_unknown` and state `refused` are all printed as `other`.
2. `mkdb.py` on a database that already has `--gcc-install-dir` writes the word a second time. It did no harm here.
3. `slip migrate run --help` is an unknown option, and the general usage text does not list `migrate run`.
4. A pass that is stopped leaves no list at all. The log stays empty until the end and `rounds/` until the first judgment, which here is over two hours. Progress can only be read from the time stamps in `store/runs`. The page should say so, and give a time per unit to expect.
5. The page gives `-j "$JOBS"`. It was left out here, because the machine's job slots decide.
