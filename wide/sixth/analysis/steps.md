| Step | From minute | Wall, s | Units or items | CPU s a unit | Slowest / mean | Workers at once | Top process at its end, MiB | Old run: from minute | Old run: wall, s | Old run: CPU s a unit | Old run: top process, MiB | Wall / old |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 646 | 1,242 | 31.8 | 2.7 | 64 | 34 | - | - | - | - | - |
| survey, read | 10.8 | 56 | 1,242 | - | - | - | 648 | - | - | - | - | - |
| survey, placements: discover | 11.7 | 171 | 1,242 | 8.4 | 3.5 | 64 | 959 | - | - | - | - | - |
| survey, placements: check | 14.6 | 166 | 1,242 | 8.1 | 2.7 | 64 | 1054 | - | - | - | - | - |
| survey, placements: rediscover | 17.3 | 27 | 176 | 7.1 | 2.1 | 64 | 1062 | - | - | - | - | - |
| survey, with placements | 17.8 | 555 | 1,242 | 26.8 | 3.0 | 65 | 1067 | - | - | - | - | - |
| fold 1 | 27.1 | 23 | 1,242 | - | - | - | 1303 | - | - | - | - | - |
| plan, placements: discover | 27.4 | 224 | 1,242 | 11.0 | 3.0 | 64 | 1303 | - | - | - | - | - |
| plan 1 | 31.2 | 638 | 1,242 | 31.3 | 3.1 | 64 | 1319 | - | - | - | - | - |
| plan 1, read | 41.8 | 36 | 1,242 | - | - | - | 2706 | - | - | - | - | - |
| reduce 1 | 42.4 | 35 | 1,242 | - | - | - | 3933 | - | - | - | - | - |
| plain map | 43.0 | 399 | 1,242 | 17.8 | 3.3 | 64 | 3871 | - | - | - | - | - |
| plain map, read 1 | 49.6 | 2 | 1,242 | - | - | - | 3959 | - | - | - | - | - |
| fold 2 | 49.6 | 26 | 1,242 | - | - | - | 3828 | - | - | - | - | - |
| plan, placements: discover | 50.1 | 227 | 1,242 | 11.2 | 2.7 | 64 | 3322 | - | - | - | - | - |
| plan, placements: check | 53.9 | 148 | 1,242 | 7.4 | 2.9 | 64 | 3322 | - | - | - | - | - |
| plan 2 | 56.3 | 662 | 1,242 | 31.9 | 3.4 | 64 | 3260 | - | - | - | - | - |
| plan 2, read | 67.4 | 36 | 1,242 | - | - | - | 4660 | - | - | - | - | - |
| reduce 2 | 68.0 | 38 | 1,242 | - | - | - | 5098 | - | - | - | - | - |
| plain map, read 2 | 68.6 | 3 | 1,242 | - | - | - | 5034 | - | - | - | - | - |
| definition sets, re-read 1 | 68.7 | 11 | 1 | 11.4 | 1.0 | 1 | 5034 | - | - | - | - | - |
| image 1 | 68.8 | 445 | 13,276 | - | - | - | 8754 | - | - | - | - | - |
| judgment 1 (**cut**, 938 finished) | 76.2 | 2932 | 1,242 | 60.6 | 4.4 | 24 | 8756 | - | - | - | - | - |

last line of the log at minute 125.1

The steps the top process does without a unit of its own in the log, summed:

| Step | Times | Wall, s | Largest, s |
|---|---|---|---|
| image | 1 | 445.1 | 445.1 |
| reduce | 2 | 72.8 | 37.8 |
| plan, read | 2 | 71.5 | 35.9 |
| survey, read | 1 | 55.8 | 55.8 |
| fold | 2 | 48.7 | 25.5 |
| plain map, read | 2 | 5.3 | 3.3 |
| compilers | 1 | 0.9 | 0.9 |
| database | 1 | 0.7 | 0.7 |
| steps file | 1 | 0.0 | 0.0 |
| store | 1 | 0.0 | 0.0 |
| all | | 701 | |

Memory of each step from the samples (every 10 s), GiB:

| Step | From minute | Samples | Workers, largest sum | Workers and top process | Container less file cache | Largest worker | Five largest by the log | Units not completed at a start |
|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 65 | 43.9 | 43.9 | 43.5 | 1.4 | 1.5, 1.4, 1.4, 1.4, 1.4 | 0 |
| survey, read | 10.8 | 6 | 0.0 | 0.6 | 3.4 | 0.0 | - | 0 |
| survey, placements: discover | 11.7 | 17 | 14.9 | 15.6 | 16.4 | 0.8 | 0.9, 0.7, 0.7, 0.7, 0.6 | 0 |
| survey, placements: check | 14.6 | 16 | 13.1 | 14.0 | 14.9 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.4 | 0 |
| survey, placements: rediscover | 17.3 | 3 | 10.8 | 11.8 | 12.6 | 0.5 | 0.5, 0.5, 0.5, 0.5, 0.5 | 0 |
| survey, with placements | 17.8 | 56 | 45.0 | 46.0 | 46.5 | 1.5 | 1.5, 1.5, 1.5, 1.4, 1.4 | 0 |
| fold 1 | 27.1 | 3 | 0.0 | 1.3 | 4.2 | 0.0 | - | 0 |
| plan, placements: discover | 27.4 | 22 | 21.6 | 22.9 | 23.7 | 0.9 | 0.9, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan 1 | 31.2 | 64 | 50.6 | 51.9 | 52.4 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 1, read | 41.8 | 4 | 0.0 | 2.7 | 6.1 | 0.0 | - | 0 |
| reduce 1 | 42.4 | 4 | 0.0 | 3.9 | 6.9 | 0.0 | - | 0 |
| plain map | 43.0 | 40 | 24.8 | 28.6 | 29.7 | 1.1 | 1.2, 1.1, 1.1, 1.1, 1.0 | 0 |
| fold 2 | 49.6 | 3 | 0.0 | 3.9 | 6.9 | 0.0 | - | 0 |
| plan, placements: discover | 50.1 | 22 | 21.7 | 25.4 | 26.2 | 0.8 | 0.9, 0.8, 0.8, 0.8, 0.8 | 0 |
| plan, placements: check | 53.9 | 15 | 13.6 | 16.9 | 17.9 | 0.4 | 0.5, 0.5, 0.4, 0.4, 0.4 | 0 |
| plan 2 | 56.3 | 66 | 49.5 | 52.7 | 53.4 | 1.8 | 1.8, 1.8, 1.7, 1.7, 1.7 | 0 |
| plan 2, read | 67.4 | 4 | 0.0 | 4.5 | 8.3 | 0.0 | - | 0 |
| reduce 2 | 68.0 | 4 | 0.0 | 5.0 | 8.1 | 0.0 | - | 0 |
| definition sets, re-read 1 | 68.7 | 1 | 0.4 | 5.3 | 8.4 | 0.4 | 0.5 | 0 |
| image 1 | 68.8 | 44 | 0.0 | 10.1 | 13.3 | 0.0 | - | 0 |
| judgment 1 | 76.2 | 294 | 26.6 | 35.1 | 74.8 | 3.3 | 3.3, 3.3, 3.2, 3.1, 2.9 | 0 |

The largest jumps of the top process between two samples:

- +1985 MiB (5764 -> 7749) at minute 68.9 to 69.1, during: image 1
- +1942 MiB (7749 -> 9691) at minute 69.1 to 69.3, during: image 1
- +1151 MiB (2809 -> 3960) at minute 42.7 to 42.9, during: reduce 1
- +1064 MiB (9256 -> 10320) at minute 71.6 to 71.8, during: image 1
- +1057 MiB (1318 -> 2375) at minute 41.7 to 41.9, during: plan 1, plan 1, read
- +966 MiB (3259 -> 4225) at minute 67.3 to 67.4, during: plan 2, plan 2, read
- +731 MiB (5033 -> 5764) at minute 68.8 to 68.9, during: definition sets, re-read 1, image 1
- +532 MiB (8724 -> 9256) at minute 69.8 to 69.9, during: image 1

Folds and images:

- minute 0.0, survey: 0 of the stored shards are of this survey
- minute 10.8, survey, read: 4276 owned files, --owned paths: 189
- minute 17.3, survey, placements: rediscover: check: 9470 cuts asked, 1242 units, 11761740 answers received, 289571 held, 11472169 not read, 55240668 bytes held, close_observed 0.420 s
- minute 27.1, fold 1: 14495 movers, 0 stayers, 0 plan gaps, 1 fixed-point steps
- minute 41.8, plan 1, read: 36604747 offers
- minute 49.6, fold 2: 14494 movers, 1 stayers, 0 plan gaps, 1 fixed-point steps
- minute 53.9, plan, placements: check: check: 2 cuts asked, 1242 units, 2484 answers received, 2 held, 2482 not read, 432 bytes held, close_observed 0.000 s
- minute 67.4, plan 2, read: 36604746 offers
- minute 68.7, definition sets, re-read 1: for units that stay: 1 readers affected, 126 sites to look up
- minute 68.8, image 1: 64 units stay in it
- minute 76.2, judgment 1: 2200 files in the image, 14430 movers, 649957 sites
- minute 76.2, judgment 1: verify src/clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp: 126.7 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/Sema/SemaNoloadLookupTest.cpp: 119.0 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/StaticAnalyzer/StoreTest.cpp: 107.5 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/Tooling/RecursiveASTVisitorTests/Concept.cpp: 97.1 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/CodeGen/Targets/ARC.cpp: 79.1 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/Analysis/FlowSensitive/MapLatticeTest.cpp: 68.5 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/StaticAnalyzer/Checkers/NonnullGlobalConstantsChecker.cpp: 61.8 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/Analysis/FlowSensitive/MatchSwitchTest.cpp: 57.5 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/AST/EvaluateAsRValueTest.cpp: 53.5 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/StaticAnalyzer/Checkers/DebugIteratorModeling.cpp: 52.2 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/AST/InheritViz.cpp: 31.0 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/Format/FormatTokenSourceTest.cpp: 27.4 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/CodeGen/CodeGenABITypes.cpp: 25.8 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/Tooling/ReplacementsYamlTest.cpp: 16.6 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/AST/ASTDumperTest.cpp: 4.5 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/DirectoryWatcher/DirectoryScanner.cpp: 4.5 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/Analysis/FlowSensitive/RecordOps.cpp: 3.6 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/Tooling/Refactoring/Rename/USRFinder.cpp: 2.0 s, interrupted
- minute 76.2, judgment 1: verify src/clang/lib/StaticAnalyzer/Checkers/WebKit/NoUncountedMembersChecker.cpp: 1.7 s, interrupted
- minute 76.2, judgment 1: verify src/clang/unittests/Lex/PPConditionalDirectiveRecordTest.cpp: 1.7 s, interrupted

Starts that waited for the memory budget:

| Step | From minute | Starts that waited | Waited, s in all | Workers then running |
|---|---|---|---|---|
| survey, placements: discover | 11.7 | 1 | 0 | 63 to 63 |
| plan, placements: discover | 27.4 | 22 | 12 | 62 to 63 |
| plain map | 43.0 | 846 | 367 | 49 to 63 |
| judgment 1 | 76.2 | 678 | 2928 | 15 to 26 |
