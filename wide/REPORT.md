# The wide stand-in, step 0: report

**State at 11:15 UTC, 2026-12-30: the section run is still going. No judgment has ended yet.**

wide database: 3,945 units (LLVM 2,702, clang 1,243); sections: 11 (clang 4, LLVM 7), largest 459 units; set-up on this machine: 6 minutes, 2.3 GiB; headers missing after item 3: 0 units; section run `clang-analysis`, first 150 of its 305 units by name order: not ended; survey 5.4 minutes; units that did not parse: 0; the rest of this line follows when the run has ended.

## Labels

x86_64 (AMD EPYC 9555P, 8 CPUs, 12 GiB container); `-std=gnu++23`; GCC 13.3.0; the front end reads libstdc++ 13 (`front_end_reads<13, 20250514>`); clang level 22 (no command names another); closed world over the section; destination full (`clang` -> `llvm`); tool `0ef546038229e8e0a247269e1111afa6e89a49c4`, front end `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`; procedure `probes/onboarding` at `30047f73e9ff3741fb3a5d85379266ad29ff739d`.

A section run is closed world over ITS database: it is a DISCOVERY run (parse failures, plan gaps, refused readers), never a proof that the tree builds.

## Set-up

- `make-wide.sh` from scratch in an empty root: copy 4 s (the source was in the file cache; 51 s when it was not), configure 12 s, generate 267 s, database 1 s, header check 76 s.
- That run missed two headers (`AttrDocTable.inc`, `OpenCLBuiltins.inc`). Their two targets were added and the generate and check steps run again on the same root: 0 of 3,945 units miss a header. The final script has not been run from an empty root.
- Nothing but the TableGen tools and the four libraries they link is compiled.
- `three-headers.patch` of `probes/closure-run-3` is still needed. Tried without it on five units: all five are refused (`invalid application of 'sizeof' to an incomplete type`, for `llvm::ForeachLoop`, `llvm::MemoryBuffer`, `llvm::DelimitedScope`), and `g++-13 -fsyntax-only` accepts all five. The script applies it.
- Left out of the database: 29 C or assembler files, 96 sources of the TableGen tools, 3 of googletest. In it: 23 main files of tools that the configuration writes.

The sections are in `SECTIONS.md`.

## Speed of the section run so far

Each row is one phase as the store records it. "Per unit" is CPU time.

| Phase | Units | Wall, s | CPU, s | CPU per unit, s | Units per minute |
|---|---|---|---|---|---|
| survey (Part A, `slip parse`) | 150 | 327 | 2,541 | 16.9 | 27.6 |
| first map of the source | 150 | 561 | 4,358 | 29.1 | 16.0 |
| second map | 150 | 161 | 1,243 | 8.3 | 55.9 |
| third map | 150 | 149 | 1,150 | 7.7 | 60.4 |
| map before the plan's image | 150 | 592 | 4,584 | 30.6 | 15.2 |
| fourth map | 150 | 960 | 7,430 | 49.5 | 9.4 |
| fifth map | 150 | 150 | 1,162 | 7.7 | 60.0 |
| map of the edited image | 150 | 3,474 | 26,885 | 179.2 | 2.6 |

The map of the edited image kept the 8 CPUs 97 % busy, so the time is CPU time of the workers and not waiting for memory, disk or a job slot.

**The map of the edited image is the slow part: 179 s of CPU per unit, against 29 s for the first map of the same units' source.** The slowdown is not even. Of the 149 units that need more than 1 s in the source map:

| Units | Number | Image map against source map |
|---|---|---|
| more than 3 times slower | 91 | all 88 of `lib/StaticAnalyzer/Checkers` (median 8.3, largest 12.1) and 3 analyzer plugins under `lib/Analysis/plugins` |
| less than 1.5 times | 55 | the rest of `lib/Analysis`, `lib/Index`, `lib/IndexSerialization` |
| between | 3 | |

The slowest is `MallocChecker.cpp`: 532 s, 44 s in the source map. By `g++-13 -M`, all 91 slow units and none of the 55 others include `clang/StaticAnalyzer/Core/PathSensitive/ProgramState.h` with the headers around it (`SVals.h`, `MemRegion.h`, `SymbolManager.h`, `Store.h`) and `llvm/ADT/ImmutableList.h`. That is where to look. Which construct in them costs the time was not found.

## Findings on `up-front.md` and its kit

1. `counts.py` does not know what this tool adds: class `plan`, kind `unit_unknown` and state `refused` are all printed as `other`.
2. `mkdb.py` on a database that already has `--gcc-install-dir` writes the word a second time. It did no harm here.
3. `slip migrate run --help` is an unknown option, and the general usage text does not list `migrate run`.
4. The log stays empty until the run ends, and `rounds/` until the first judgment ends (over an hour here). Progress can only be read from the time stamps in `store/runs`.

## Not done

- The section run has not ended.
- The final `make-wide.sh` from an empty root (see "Set-up").
