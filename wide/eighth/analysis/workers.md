## The worker processes of the judgment

results seen 1241, of 1242 readers; processes 1241; event losses 0
results a process, smallest 1, median 1, largest 1
starts that were not the first: 0


## Ten readers with a result, at random

* `lib/Basic/IdentifierTable.cpp`
  * start 1: end completed, began at minute 3.6 of the judgment, 16 s, peak 0.61 GiB
  * process 94971, its result number 1, at minute 3.9; before it: nothing

* `lib/Basic/Targets/CSKY.cpp`
  * start 1: end completed, began at minute 22.5 of the judgment, 17 s, peak 0.49 GiB
  * process 100328, its result number 1, at minute 22.8; before it: nothing

* `unittests/Tooling/RecursiveASTVisitorTests/LambdaTemplateParams.cpp`
  * start 1: end completed, began at minute 41.7 of the judgment, 139 s, peak 2.13 GiB
  * process 106136, its result number 1, at minute 44.0; before it: nothing

* `tools/libclang/Rewrite.cpp`
  * start 1: end completed, began at minute 40.4 of the judgment, 79 s, peak 1.37 GiB
  * process 105439, its result number 1, at minute 41.7; before it: nothing

* `lib/CodeGen/CGOpenCLRuntime.cpp`
  * start 1: end completed, began at minute 31.3 of the judgment, 144 s, peak 2.22 GiB
  * process 102796, its result number 1, at minute 33.7; before it: nothing

* `lib/Driver/ToolChains/InterfaceStubs.cpp`
  * start 1: end completed, began at minute 38.7 of the judgment, 29 s, peak 0.83 GiB
  * process 104890, its result number 1, at minute 39.2; before it: nothing

* `lib/StaticAnalyzer/Checkers/DynamicTypeChecker.cpp`
  * start 1: end completed, began at minute 28.8 of the judgment, 119 s, peak 1.79 GiB
  * process 102167, its result number 1, at minute 30.8; before it: nothing

* `unittests/Index/IndexTests.cpp`
  * start 1: end completed, began at minute 18.9 of the judgment, 108 s, peak 2.05 GiB
  * process 99100, its result number 1, at minute 20.7; before it: nothing

* `lib/CodeGen/Targets/TCE.cpp`
  * start 1: end completed, began at minute 38.5 of the judgment, 140 s, peak 2.17 GiB
  * process 104831, its result number 1, at minute 40.8; before it: nothing

* `lib/Analysis/LiveVariables.cpp`
  * start 1: end completed, began at minute 16.1 of the judgment, 77 s, peak 1.27 GiB
  * process 98300, its result number 1, at minute 17.4; before it: nothing

## Peak of the judging worker over the peak of the same unit in the plain map

the map: record map.9223372036854775808, number 8 of the maps (the estimate of 1242 of 1242 starts is 3.5 times its peak)
units 1242; median 3.06, 90th percentile 3.31, 99th 3.43, largest 3.51

| Unit | Ratio | Judgment, GiB | Plain map, GiB |
|---|---|---|---|
| `lib/AST/ItaniumCXXABI.cpp` | 3.51 | 1.21 | 0.35 |
| `lib/AST/DeclBase.cpp` | 3.49 | 1.24 | 0.36 |
| `lib/AST/ASTDiagnostic.cpp` | 3.47 | 1.10 | 0.32 |
| `lib/AST/QualTypeNames.cpp` | 3.47 | 1.12 | 0.32 |
| `lib/Tooling/InterpolatingCompilationDatabase.cpp` | 3.47 | 0.89 | 0.26 |
