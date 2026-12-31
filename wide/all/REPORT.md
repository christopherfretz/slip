all of clang, 1224 units (18 left out: did not parse), 64 CPUs: first judgment reached n at minute -; ended by itself y (exit 1, stop pass_abandoned); list n: - items, - roots, conflicts -, gaps -, blocked readers - of 1224, accepted -; plan rounds before the judgment 3; top process peak 6.9 GiB (the tool's figure); all processes peak 59.7 GiB (sampled every 10 s)

# One pass over all of clang: refused at its first image

**No: the pass did not reach a judgment and wrote no list.** It ended by itself after 129.1 minutes, 36 minutes before the stop I had set. Memory and time were not the reason. The tool had planned all 1,224 units three times and was building the first image, the step right before the judgment, when it refused:

```
site ladder apply: Invalid("head obligation at 2496: `callee` meant as two entities (uses_disagree)")
```

One place in one macro of one file stops the whole pass. Nothing was published, and no unit was judged (`not_decided` 1,224).

Every figure here is from **one run**. Minutes are counted from the start of `slip migrate run`.

## Where it was refused, and why

The message gives a byte and no file. The place is `clang/lib/ASTMatchers/Dynamic/Registry.cpp:75`:

```cpp
#define SPECIFIC_MATCHER_OVERLOAD(name, Id)                                    \
  static_cast<::clang::ast_matchers::name##_Type##Id>(                         \
      ::clang::ast_matchers::name)
```

Byte 2496 is the end of the last `name`. The plan rewrites the `::clang::ast_matchers` before it (bytes 2469 to 2490, one of the places marked `proposed`). I looked at all 774,181 places of the last round: this is the only proposed edit that is followed by a name of a macro body ending at that byte.

`REGISTER_OVERLOADED_2(callee)` (line 108) uses the macro twice, with `Id` 0 and 1. `callee` has two overloads (`ASTMatchers.h:3930` and `:3960`), and each `static_cast` picks another one. So the same written name means two functions at one place.

What the code says (`merge_heads` in `crates/slip_apply/src/build.rs`; read, not tried): for a name that a macro argument delivers, one place may have only one meaning per spelling. Two meanings are an error of the whole image, and the pass is then abandoned. Both overloads move to the same namespace, so by the source the edited text would be the same for both.

- The message names only the first clash. Ten more names use `REGISTER_OVERLOADED_2` (`hasPrefix`, `hasType`, `loc` and others), and `equals` uses the same macro three times. Whether other files hold more such places is unknown.
- The file belongs to the section `clang-tooling`. The two sections run so far did not contain it.

## Labels

x86_64 (AMD EPYC 9555P, 64 CPUs), container of 109 GiB; LLVM and clang 19.1.7 with `three-headers.patch`; `-std=gnu++23`; GCC 13, the front end reads libstdc++ 13 (`front_end_reads<13, 20250514>`); clang level 22 (no command names another); `clang` -> `llvm`, destination **full**; closed world over all of clang, 189 owned folders.

- Tool: `8c674a68006b7c100dccba48c7a3fe1ae82db1a2` (`main`), front end `58f15ae50cba7a6a2ea77d9627c485bd3b71878d`, profile `release`. The first section ran with `8c7e7c25cff3`, so the comparison below is also between two versions of the tool.
- Kit: `probes/onboarding` at `2c80dfe4cce32e5bb58f983adaa2227310040149`. Stand-in: `probes/wide-llvm` at `b87bf18484972f8402a1591ba3d443f49af5b8fd`.
- Set-up: build of the tool 3.6 minutes, stand-in 4.3 minutes, survey by `slip parse` 6.1 minutes.
- 18 units were left out because the front end refuses them, the same 18 as in `wide/full/REPORT.md`: 16 with `sizeof` of an incomplete type in `unique_ptr.h` of libstdc++ 13, 2 with an undeclared `uint8_t`. One more entry of the database is a second copy of the same unit, so 1,225 entries are 1,224 units.
- After the run no process of the tool was left, and the job slots showed `over` 0 and `lost` 0. The kernel killed nothing.

**The script.** `wide/all/run.sh` is `wide/full/run.sh` with the pass command of `wide/run-section-80g.sh`. Changes: `--memory 72G`; `--judge-rounds 1`; `--max-rounds 12`; no profiler; samples every 10 s; the stop is SIGTERM only, at minute 165 (not needed); the kit is taken from `probes/onboarding`; the counts are written at the end. The tool refused no option. The same command was tried before on 8 units and went through to a list; that trial is not part of any figure here.

## (b) Every step

The last two columns compare with `clang-analysis` (305 units). The last one is the wall time over 4 times the section's: about 1 means that the step grows with the number of units, more means worse. Rows with `-` have no equal in the section, or too few units to compare.

| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | First section: wall, s; CPU s a unit | Wall / 4 x section |
|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 665 | 1,224 | 33.4 | 2.8 | 64 | 29 | 196; 36.1 | 0.85 |
| survey, read | 11.1 | 32 | 1,224 | - | - | - | 540 | 8.8; - | 0.91 |
| survey, placements: discover | 11.7 | 176 | 1,224 | 8.8 | 2.7 | 64 | 843 | 56; 10.1 | 0.79 |
| survey, placements: check | 14.6 | 170 | 1,224 | 8.5 | 2.7 | 64 | 938 | 50; 9.2 | 0.85 |
| survey, placements: rediscover | 17.4 | 28 | 174 | 7.4 | 2.2 | 64 | 946 | 5; 5.2 | - |
| survey, with placements | 17.9 | 571 | 1,224 | 28.0 | 2.9 | 64 | 951 | 156; 28.6 | 0.92 |
| fold 1 | 27.4 | 23 | 1,224 | - | - | - | 1180 | 8.2; - | 0.70 |
| plan, placements: discover | 27.8 | 283 | 1,224 | 14.0 | 3.0 | 64 | 1534 | 73; 13.7 | 0.97 |
| plan, placements: check | 32.5 | 168 | 1,224 | 8.4 | 2.7 | 64 | 1705 | 50; 9.4 | 0.84 |
| plan, placements: rediscover | 35.3 | 66 | 283 | 11.9 | 2.7 | 64 | 1734 | 8; 5.2 | - |
| plan 1 | 36.4 | 720 | 1,224 | 35.0 | 2.9 | 64 | 1735 | 171; 31.7 | 1.05 |
| plan 1, read | 48.4 | 252 | 1,224 | - | - | - | 3015 | 7.4; - | 8.53 |
| reduce 1 | 52.6 | 210 | 1,224 | - | - | - | 3747 | 5.8; - | 8.98 |
| plain map | 56.1 | 436 | 1,224 | 15.2 | 3.7 | 52 | 3747 | 128; 23.8 | 0.85 |
| plain map, read 1 | 63.4 | 62 | 1,224 | - | - | - | 3747 | 3.3; - | 4.70 |
| fold 2 | 64.4 | 25 | 1,224 | - | - | - | 3681 | 8.2; - | 0.77 |
| plan, placements: discover | 64.8 | 282 | 1,224 | 13.9 | 3.0 | 64 | 3681 | 75; 13.7 | 0.94 |
| plan, placements: check | 69.5 | 166 | 1,224 | 8.3 | 2.7 | 64 | 3681 | 50; 9.4 | 0.83 |
| plan, placements: rediscover | 72.3 | 69 | 308 | 11.5 | 2.9 | 64 | 3681 | 9; 5.2 | - |
| plan 2 | 73.5 | 717 | 1,224 | 34.6 | 2.9 | 64 | 3681 | 172; 31.6 | 1.04 |
| plan 2, read | 85.4 | 250 | 1,224 | - | - | - | 3681 | 7.4; - | 8.45 |
| reduce 2 | 89.6 | 205 | 1,224 | - | - | - | 3877 | 5.8; - | 8.76 |
| plain map, read 2 | 93.0 | 57 | 1,224 | - | - | - | 3877 | 3.3; - | 4.30 |
| fold 3 | 94.0 | 28 | 1,224 | - | - | - | 3879 | 8.2; - | 0.85 |
| plan, placements: discover | 94.4 | 312 | 1,224 | 10.7 | 3.1 | 64 | 3879 | 75; 13.7 | 1.04 |
| plan, placements: check | 99.6 | 165 | 1,224 | 8.3 | 2.7 | 64 | 3879 | 50; 9.4 | 0.83 |
| plan, placements: rediscover | 102.3 | 68 | 308 | 11.5 | 2.8 | 64 | 3879 | 9; 5.2 | - |
| plan 3 | 103.5 | 718 | 1,224 | 34.6 | 2.9 | 64 | 3879 | - | - |
| plan 3, read | 115.5 | 267 | 1,224 | - | - | - | 3885 | 7.4; - | 9.04 |
| reduce 3 | 119.9 | 216 | 1,224 | - | - | - | 3898 | 5.8; - | 9.21 |
| plain map, read 3 | 123.5 | 62 | 1,224 | - | - | - | 3898 | 3.3; - | 4.66 |
| definition sets, re-read 1 | 124.5 | 255 | 858 | 11.5 | 2.5 | 49 | 3898 | - | - |
| image 1 | 128.8 | 10 | 216,368 | - | - | - | 5487 | 2.1; - | 1.17 |
| publication | 128.9 | 7 | - | - | - | - | 5487 | 7.9; - | 0.22 |

- **What workers do grows with the units**: every such step is between 0.8 and 1.05.
- **What the top process does alone after a plan does not.** Reading the plans takes 8.5 to 9.0 times 4 sections, `reduce` 8.8 to 9.2 times, reading the map 4.3 to 4.7 times. The tool's own step list gives no reason, and none was measured.
- The top process alone took **1,709 s in all, 28.5 of the 129 minutes**: reading the plans 770 s, `reduce` 631 s, reading the maps 181 s, folds 76 s, reading the survey 32 s, image 10 s, publication 7 s, the rest 2 s.
- Against the older run over all of clang (`wide/full/REPORT.md`, which was cut in its first plan at minute 158): the survey with placements took 571 s (2,407 then), the first discovery of placements for the plan 283 s (3,034), the rediscovery 66 s (1,920). The whole plan 1 now takes 720 s.

**Three plan rounds.** Each later round plans all units again and took about 30 minutes (minutes 64.4 to 94.0 and 94.0 to 124.5).

| Fold | Movers | Stayers | Pins before it |
|---|---|---|---|
| 1 | 13,790 | 586 | 0 |
| 2 | 13,304 | 1,072 | 485 |
| 3 | 13,303 | 1,073 | 1 more |

The third round had one cause: `clang::AttributeCommonInfo`, whose opening at `clang/include/clang/AST/Attr.h:35` could not be written (`stay_not_honoured`). 473 of the 485 pins of the second round come from one opening, `clang/include/clang/AST/ASTFwd.h:17`.

## (c) Memory

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 67 | 43.2 | 43.2 | 42.6 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.3 | 0 |
| survey, read | 11.1 | 3 | 0.0 | 0.4 | 3.0 | 0.0 | - | 0 |
| survey, placements: discover | 11.7 | 18 | 17.4 | 17.9 | 18.5 | 0.7 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 17 | 13.3 | 14.1 | 14.7 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.4 | 3 | 11.2 | 12.1 | 12.7 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.9 | 57 | 46.2 | 47.1 | 47.4 | 1.5 | 1.5, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.4 | 2 | 0.0 | 1.2 | 3.8 | 0.0 | - | 0 |
| plan, placements: discover | 27.8 | 28 | 24.3 | 25.4 | 25.9 | 1.3 | 1.4, 1.4, 1.4, 1.4, 1.3 | 0 |
| plan, placements: check | 32.5 | 17 | 16.5 | 18.0 | 18.7 | 0.6 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 35.3 | 7 | 21.7 | 23.4 | 23.8 | 1.1 | 1.1, 1.1, 1.1, 1.1, 1.1 | 0 |
| plan 1 | 36.4 | 72 | 56.2 | 57.9 | 58.2 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.3 | 0 |
| plan 1, read | 48.4 | 25 | 0.0 | 2.9 | 6.5 | 0.0 | - | 0 |
| reduce 1 | 52.6 | 21 | 0.0 | 3.7 | 6.6 | 0.0 | - | 0 |
| plain map | 56.1 | 43 | 17.8 | 21.4 | 23.0 | 1.2 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| plain map, read 1 | 63.4 | 7 | 0.0 | 3.7 | 6.6 | 0.0 | - | 0 |
| fold 2 | 64.4 | 2 | 0.0 | 3.7 | 6.6 | 0.0 | - | 0 |
| plan, placements: discover | 64.8 | 28 | 24.5 | 28.1 | 28.8 | 1.4 | 1.4, 1.4, 1.4, 1.4, 1.3 | 0 |
| plan, placements: check | 69.5 | 17 | 16.5 | 20.1 | 21.1 | 0.5 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 72.3 | 7 | 20.2 | 23.8 | 24.4 | 1.1 | 1.1, 1.1, 1.1, 1.1, 1.1 | 0 |
| plan 2 | 73.5 | 71 | 56.1 | 59.7 | 60.3 | 2.5 | 2.5, 2.3, 2.3, 2.3, 2.3 | 0 |
| plan 2, read | 85.4 | 25 | 0.0 | 3.6 | 8.7 | 0.0 | - | 0 |
| reduce 2 | 89.6 | 21 | 0.0 | 3.9 | 8.3 | 0.0 | - | 0 |
| plain map, read 2 | 93.0 | 6 | 0.0 | 3.8 | 8.2 | 0.0 | - | 0 |
| fold 3 | 94.0 | 2 | 0.0 | 3.8 | 8.3 | 0.0 | - | 0 |
| plan, placements: discover | 94.4 | 32 | 16.1 | 19.9 | 23.0 | 1.4 | 1.4, 1.4, 1.4, 1.4, 1.3 | 0 |
| plan, placements: check | 99.6 | 17 | 15.2 | 19.0 | 21.5 | 0.6 | 0.8, 0.6, 0.6, 0.6, 0.6 | 0 |
| plan, placements: rediscover | 102.3 | 7 | 20.8 | 24.6 | 26.8 | 1.1 | 1.1, 1.1, 1.1, 1.1, 1.1 | 0 |
| plan 3 | 103.5 | 71 | 55.6 | 59.4 | 61.8 | 2.3 | 2.5, 2.3, 2.3, 2.3, 2.3 | 0 |
| plan 3, read | 115.5 | 27 | 0.0 | 3.8 | 10.0 | 0.0 | - | 0 |
| reduce 3 | 119.9 | 22 | 0.0 | 3.9 | 9.4 | 0.0 | - | 0 |
| plain map, read 3 | 123.5 | 6 | 0.0 | 3.8 | 9.3 | 0.0 | - | 0 |
| definition sets, re-read 1 | 124.5 | 25 | 12.6 | 16.4 | 20.8 | 0.7 | 0.7, 0.7, 0.7, 0.7, 0.7 | 0 |
| image 1 | 128.8 | 1 | 0.0 | 5.0 | 10.5 | 0.0 | - | 0 |
| publication | 128.9 | 1 | 0.0 | 5.4 | 10.9 | 0.0 | - | 0 |

- No unit was started twice, no worker was killed, and 0 worker minutes were lost, in every step for which the tool keeps records (all but the last re-read, where the log shows 858 of 858 done).
- **Most of all:** 59.7 GiB for all processes, at minute 74 in plan 2 (61.8 GiB for the container without file cache, in plan 3). The 100 GiB mark was never near.
- **One worker alone:** at most 17 s in all for any step, its three runs together (`analysis/narrow.txt`), so there was no stretch of two minutes.
- **The top process** has a peak of 7,097 MiB (6.9 GiB) by the tool, reached at the very end. The highest of my samples is 5,486 MiB, so the peak was short. Its two largest jumps between samples: +1,202 MiB at minute 128.6 to 128.8, when the image began, and +577 MiB at minute 54, in `reduce 1`. After `reduce 1` it stayed between 3.7 and 3.9 GiB until the image.

**The memory budget held workers back while memory was free.** In three steps the log says that starts waited for the budget. The workers of the plain map together used 17.8 GiB of the 72:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| survey, placements: discover | 11.7 | 11 | 4 | 63 to 63 |
| plan, placements: discover | 27.8 | 4 | 1 | 63 to 63 |
| plain map | 56.1 | 839 | 413 | 37 to 53 |
| plan, placements: discover | 94.4 | 846 | 291 | 36 to 52 |
| definition sets, re-read 1 | 124.5 | 732 | 238 | 35 to 50 |

By the code the tool admits a unit on an estimate of its memory, not on what it uses. In these steps the estimate must have been far above the use. I did not measure how much time this cost.

## (d) The list

There is none, so there are no items, roots or unknown digests to show. `counts.py` gives what the summary has: `analysis/counts.txt`.

**The roots of the two sections.** Whether they are gone is **not measured**: only a judgment can say it. What the last plan shows is whether the entities behind them would now move:

| Root in a section | Entity behind it | In the last plan here |
|---|---|---|
| `unknown type name 'StringRef'` in `Lex`, `APINotes`, `CodeGen` | `clang::StringRef` | moves, and the three folders are now owned |
| `use of undeclared identifier 'BO_PtrMemD'` | `clang::BinaryOperatorKind`, not owned by that section | moves |
| `DependenceFlags.h:148`, operators of a bitmask enumeration | `clang::TypeDependenceScope`, stayed in the section (`S1`) | moves, with `clang::operator\|` and `clang::operator&` |
| `TargetInfo.h:979`, the same | `clang::FloatModeKind`, stayed in the section (`S1`) | moves |

So the cause named for each of them in the section report is no longer in the plan. That is a reason to expect them gone, not a proof.

**Stayers by reason**, from the last fold of each run:

| Reason | all of clang | `clang-analysis` | `clang-ast-sema` |
|---|---|---|---|
| `S1` dependency | **0** | 106 | 2,150 |
| `S6` pin (opening that cannot be written) | 486 | 3 | 0 |
| `S7` dependent to primary | 377 | 24 | 8 |
| `S7` primary to dependent | 115 | 0 | 4 |
| `PhysicalFriend` | 85 | 0 | 421 |
| `S2` | 10 | 0 | 0 |
| **All** | **1,073** | 133 | 2,583 |
| Movers | 13,303 | 2,152 | 2,857 |

Without the cut no entity stays because of a dependency. 482 of the 486 pins are `stay_not_honoured`, 4 are `unkeyed_unit`; the six openings are at the top of `analysis/stayers.txt`, and every other stayer is in it by name.

`counts.py` prints 0 movers and 14,376 stayers for this run. That is because an abandoned pass moves nothing: the 13,303 rows of `-:abandoned` are the movers of the last fold.

## (e) How far it was

- It stopped in `image 1`, after 10 s, with 216,368 edits given to it. The next step would have been judgment 1. The log's end is in `analysis/log-steps.txt`.
- No step stood still, so no stack samples were taken.
- **When the judgment would have ended** (an estimate from the sections, not a measurement), counted from minute 129 and with the step growing with the units:
  - at the cost of `clang-analysis`: 1,129 s x 1,224 / 305 = 4,531 s = 76 minutes, so at about minute 204, after the stop at minute 165;
  - at the cost of `clang-ast-sema`: 92 s x 1,224 / 308 = 366 s = 6 minutes, so at about minute 135. That section was cheap because most of its image did not parse.
  - Reading the judgment and writing the list come on top. If they grow like reading the plans, they are more than 4 times a section's.
- In `clang-analysis` the workers of the judgment used the whole budget of 80 GiB. Here the budget is 72 GiB, so units could be started again there; that is not in the estimate.

## (f) Not measured

- The judgment, its cost and its memory; the list and everything on it; the digests; whether any root of the sections is gone.
- Whether more places clash like `callee`, in this file or in others. The tool stops at the first.
- Whether the refusal could be seen earlier than at the image, or in a run of `clang-tooling` alone.
- Why reading the plans and `reduce` grow faster than the units: no profile was taken.
- How far the estimates of memory were off, and what the waiting cost.
- The spread between runs: there is one run. Its times are also those of a machine on which small read-only scripts ran beside the tool.
- The 18 units left out.

## Files

- `run.sh`, `survey.sh`, `join.py`: the run. `steps.py`: the tables of (b) and (c) from the log and the samples. `blocking.py`: the tables of (d) for a run that has a list; it had nothing to do here.
- `analysis/`: `steps.md` (all tables), `records.md` (admission and the slowest units of each step), `narrow.txt`, `counts.txt`, `stayers.txt`, `result.txt`, `log-steps.txt`.
- `summary.json` (366 MiB) and `round-3.json` (273 MiB) stay on the machine.
