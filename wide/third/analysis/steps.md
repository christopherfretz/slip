| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 659 | 1,242 | 32.4 | 2.7 | 64 | 34 | - | - | - | - | - |
| survey, read | 11.0 | 56 | 1,242 | - | - | - | 650 | - | - | - | - | - |
| survey, placements: discover | 11.9 | 171 | 1,242 | 8.4 | 2.9 | 64 | 960 | - | - | - | - | - |
| survey, placements: check | 14.8 | 167 | 1,242 | 8.2 | 2.8 | 64 | 1056 | - | - | - | - | - |
| survey, placements: rediscover | 17.6 | 28 | 176 | 7.2 | 2.2 | 64 | 1064 | - | - | - | - | - |
| survey, with placements | 18.0 | 562 | 1,242 | 27.2 | 2.9 | 64 | 1069 | - | - | - | - | - |
| fold 1 | 27.4 | 23 | 1,242 | - | - | - | 1302 | - | - | - | - | - |
| plan, placements: discover | 27.8 | 242 | 1,242 | 12.0 | 2.8 | 64 | 1302 | - | - | - | - | - |
| plan 1 | 31.8 | 670 | 1,242 | 33.1 | 2.8 | 64 | 1319 | - | - | - | - | - |
| plan 1, read | 43.0 | 36 | 1,242 | - | - | - | 2992 | - | - | - | - | - |
| reduce 1 | 43.6 | 37 | 1,242 | - | - | - | 4225 | - | - | - | - | - |
| plain map | 44.2 | 400 | 1,242 | 17.9 | 3.2 | 63 | 3913 | - | - | - | - | - |
| plain map, read 1 | 50.9 | 2 | 1,242 | - | - | - | 4174 | - | - | - | - | - |
| fold 2 | 50.9 | 24 | 1,242 | - | - | - | 3961 | - | - | - | - | - |
| plan, placements: discover | 51.3 | 244 | 1,242 | 12.1 | 2.8 | 64 | 3652 | - | - | - | - | - |
| plan, placements: check | 55.4 | 150 | 1,242 | 7.4 | 2.8 | 64 | 3652 | - | - | - | - | - |
| plan 2 | 57.9 | 685 | 1,242 | 33.2 | 2.7 | 64 | 3652 | - | - | - | - | - |
| plan 2, read | 69.3 | 36 | 1,242 | - | - | - | 5424 | - | - | - | - | - |
| reduce 2 | 69.9 | 38 | 1,242 | - | - | - | 5901 | - | - | - | - | - |
| plain map, read 2 | 70.5 | 4 | 1,242 | - | - | - | 5510 | - | - | - | - | - |
| definition sets, re-read 1 | 70.6 | 17 | 12 | 11.3 | 1.5 | 10 | 5510 | - | - | - | - | - |
| image 1 | 70.9 | 434 | 194,559 | - | - | - | 9296 | - | - | - | - | - |
| judgment 1 | 78.1 | 1562 | 1,242 | 22.7 | 3.8 | 31 | 9297 | - | - | - | - | - |
| judgment 1, read | 104.2 | 44 | 1,242 | - | - | - | 10986 | - | - | - | - | - |
| compiled comparison 1 | 104.9 | 34 | 0 | - | - | - | 13338 | - | - | - | - | - |
| reduce 3 | 105.5 | 11 | 1,242 | - | - | - | 14113 | - | - | - | - | - |
| image 2 | 105.7 | 29 | 196,138 | - | - | - | 13986 | - | - | - | - | - |
| reduce 4 | 106.1 | 11 | 1,242 | - | - | - | 14064 | - | - | - | - | - |
| image 3 | 106.3 | 26 | 196,138 | - | - | - | 16080 | - | - | - | - | - |
| judgment 2 (**cut**, 1160 finished) | 106.8 | 3203 | 1,242 | 24.7 | 3.3 | 11 | 15714 | - | - | - | - | - |

last line of the log at minute 160.1

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| image | 3 | 489.1 | 433.6 |
| reduce | 4 | 97.9 | 38.5 |
| plan, read | 2 | 72.2 | 36.3 |
| survey, read | 1 | 56.3 | 56.3 |
| fold | 2 | 46.8 | 23.7 |
| judgment, read | 1 | 44.0 | 44.0 |
| compiled comparison | 1 | 33.8 | 33.8 |
| plain map, read | 2 | 6.4 | 4.2 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 848 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 66 | 43.2 | 43.3 | 42.8 | 1.4 | 1.5, 1.4, 1.4, 1.3, 1.3 | 0 |
| survey, read | 11.0 | 6 | 0.0 | 0.6 | 3.3 | 0.0 | - | 0 |
| survey, placements: discover | 11.9 | 17 | 16.6 | 17.2 | 18.0 | 0.6 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.8 | 17 | 15.1 | 16.1 | 16.8 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.6 | 3 | 12.4 | 13.4 | 14.2 | 0.4 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 18.0 | 57 | 46.2 | 47.3 | 47.7 | 1.6 | 1.6, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.4 | 2 | 0.0 | 1.3 | 4.1 | 0.0 | - | 0 |
| plan, placements: discover | 27.8 | 24 | 23.8 | 25.1 | 25.8 | 0.9 | 0.9, 0.9, 0.9, 0.8, 0.8 | 0 |
| plan 1 | 31.8 | 67 | 51.7 | 53.0 | 53.4 | 1.7 | 1.8, 1.7, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 43.0 | 4 | 0.0 | 2.9 | 6.3 | 0.0 | - | 0 |
| reduce 1 | 43.6 | 3 | 0.0 | 3.8 | 6.8 | 0.0 | - | 0 |
| plain map | 44.2 | 40 | 22.8 | 26.9 | 28.2 | 1.1 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| fold 2 | 50.9 | 2 | 0.0 | 4.3 | 7.2 | 0.0 | - | 0 |
| plan, placements: discover | 51.3 | 24 | 24.4 | 28.3 | 29.1 | 0.9 | 0.9, 0.9, 0.8, 0.8, 0.8 | 0 |
| plan, placements: check | 55.4 | 15 | 14.1 | 17.6 | 18.7 | 0.4 | 0.5, 0.5, 0.4, 0.4, 0.4 | 0 |
| plan 2 | 57.9 | 69 | 53.7 | 57.3 | 57.8 | 1.7 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 2, read | 69.3 | 3 | 0.0 | 5.2 | 9.0 | 0.0 | - | 0 |
| reduce 2 | 69.9 | 4 | 0.0 | 5.9 | 9.0 | 0.0 | - | 0 |
| definition sets, re-read 1 | 70.6 | 1 | 4.3 | 9.6 | 12.5 | 0.5 | 0.7, 0.7, 0.6, 0.6, 0.5 | 0 |
| image 1 | 70.9 | 44 | 0.0 | 11.4 | 14.5 | 0.0 | - | 0 |
| judgment 1 | 78.1 | 156 | 72.3 | 81.4 | 90.2 | 6.2 | 6.2, 6.2, 6.2, 6.2, 6.2 | {'killed_memory': 101} |
| judgment 1, read | 104.2 | 4 | 0.0 | 10.2 | 23.1 | 0.0 | - | 0 |
| compiled comparison 1 | 104.9 | 4 | 0.0 | 15.3 | 28.3 | 0.0 | - | 0 |
| reduce 3 | 105.5 | 1 | 0.0 | 14.1 | 27.1 | 0.0 | - | 0 |
| image 2 | 105.7 | 3 | 0.0 | 17.4 | 31.1 | 0.0 | - | 0 |
| reduce 4 | 106.1 | 1 | 0.0 | 14.0 | 28.8 | 0.0 | - | 0 |
| image 3 | 106.3 | 2 | 0.0 | 18.8 | 33.6 | 0.0 | - | 0 |
| judgment 2 | 106.8 | 321 | 35.8 | 51.2 | 64.4 | 6.2 | 6.2, 6.2, 6.2, 6.2, 6.2 | 0 |

The largest jumps of the top process between two samples:

- +4302 MiB (7368 -> 11670) at minute 71.1 to 71.3, during: image 1
- +4090 MiB (15154 -> 19244) at minute 106.4 to 106.6, during: image 3
- +3197 MiB (12437 -> 15634) at minute 105.3 to 105.4, during: compiled comparison 1
- +2041 MiB (14680 -> 16721) at minute 105.8 to 105.9, during: image 2
- +1429 MiB (11008 -> 12437) at minute 105.1 to 105.3, during: compiled comparison 1
- +1407 MiB (3651 -> 5058) at minute 69.3 to 69.4, during: plan 2, plan 2, read
- +1167 MiB (1319 -> 2486) at minute 42.9 to 43.1, during: plan 1, plan 1, read
- +1103 MiB (16721 -> 17824) at minute 105.9 to 106.1, during: image 2

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 11.0, survey, read: 4275 owned files, --owned paths: 189
- minute 17.6, survey, placements: rediscover: check: 9470 cuts asked, 1242 units, 11761740 answers received, 289571 held, 11472169 not read, 55240668 bytes held, close_observed 0.524 s
- minute 27.4, fold 1: 14494 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 43.0, plan 1, read: 36630898 offers
- minute 50.9, fold 2: 14491 movers, 3 stayers, 0 plan gaps, 1 fixed-point steps
- minute 55.4, plan, placements: check: check: 4 cuts asked, 1242 units, 4968 answers received, 6 held, 4962 not read, 1344 bytes held, close_observed 0.000 s
- minute 69.3, plan 2, read: 36630851 offers
- minute 70.6, definition sets, re-read 1: for units that stay: 13 readers affected, 796 sites to look up
- minute 70.9, image 1: 151 units stay in it
- minute 78.1, judgment 1: 2210 files in the image, 14340 movers, 569392 sites
- minute 105.7, image 2: 151 units stay in it
- minute 106.3, image 3: 151 units stay in it
- minute 106.8, judgment 2: 2210 files in the image, 14340 movers, 569407 sites
- minute 106.8, judgment 2: verify src/clang/unittests/Tooling/RecursiveASTVisitorTests/LambdaTemplateParams.cpp: 23.6 s, interrupted
- minute 106.8, judgment 2: verify src/clang/unittests/Tooling/RecursiveASTVisitorTests/TraversalScope.cpp: 19.4 s, interrupted
- minute 106.8, judgment 2: verify src/clang/lib/Analysis/plugins/SampleAnalyzer/MainCallChecker.cpp: 16.2 s, interrupted
- minute 106.8, judgment 2: verify src/clang/lib/AST/Interp/Source.cpp: 13.0 s, interrupted
- minute 106.8, judgment 2: verify src/clang/lib/CodeGen/CGCUDARuntime.cpp: 7.0 s, interrupted
- minute 106.8, judgment 2: verify src/clang/lib/Sema/SemaAVR.cpp: 6.4 s, interrupted
- minute 106.8, judgment 2: verify src/clang/lib/Driver/ToolChains/TCE.cpp: 5.7 s, interrupted
- minute 106.8, judgment 2: verify src/clang/lib/StaticAnalyzer/Frontend/ModelConsumer.cpp: 5.0 s, interrupted
- minute 106.8, judgment 2: verify src/clang/lib/Tooling/Inclusions/IncludeStyle.cpp: 4.2 s, interrupted

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| plan, placements: discover | 27.8 | 28 | 13 | 62 to 63 |
| plain map | 44.2 | 843 | 366 | 49 to 63 |
| judgment 1 | 78.1 | 1085 | 1526 | 1 to 36 |
| judgment 2 | 106.8 | 1155 | 3198 | 9 to 9 |
