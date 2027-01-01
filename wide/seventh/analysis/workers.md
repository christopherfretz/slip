## The worker processes of the judgment

results seen 1242, of 1242 readers; processes 1242; event losses 0
results a process, smallest 1, median 1, largest 1
starts that were not the first: 0

## The readers that were asked for

* `lib/Driver/ToolChains/Gnu.cpp`
  * start 1: end completed, began at minute 2.6 of the judgment, 33 s, peak 0.92 GiB
  * process 92686, its result number 1, at minute 3.1; before it: nothing

* `lib/Sema/ParsedAttr.cpp`
  * start 1: end completed, began at minute 22.5 of the judgment, 109 s, peak 1.80 GiB
  * process 98135, its result number 1, at minute 24.3; before it: nothing

* `lib/Driver/ToolChains/Gnu.cpp`
  * start 1: end completed, began at minute 2.6 of the judgment, 33 s, peak 0.92 GiB
  * process 92686, its result number 1, at minute 3.1; before it: nothing

* `lib/Sema/ParsedAttr.cpp`
  * start 1: end completed, began at minute 22.5 of the judgment, 109 s, peak 1.80 GiB
  * process 98135, its result number 1, at minute 24.3; before it: nothing

## Ten readers with a result, at random

* `lib/ARCMigrate/TransUnusedInitDelegate.cpp`
  * start 1: end completed, began at minute 40.5 of the judgment, 86 s, peak 1.34 GiB
  * process 104993, its result number 1, at minute 41.9; before it: nothing

* `lib/FrontendTool/ExecuteCompilerInvocation.cpp`
  * start 1: end completed, began at minute 22.9 of the judgment, 113 s, peak 1.99 GiB
  * process 98252, its result number 1, at minute 24.8; before it: nothing

* `unittests/Interpreter/InterpreterTest.cpp`
  * start 1: end completed, began at minute 20.0 of the judgment, 165 s, peak 2.81 GiB
  * process 96584, its result number 1, at minute 22.7; before it: nothing

* `tools/clang-refactor/TestSupport.cpp`
  * start 1: end completed, began at minute 19.9 of the judgment, 55 s, peak 1.23 GiB
  * process 96556, its result number 1, at minute 20.8; before it: nothing

* `lib/Serialization/ASTWriter.cpp`
  * start 1: end completed, began at minute 0.0 of the judgment, 199 s, peak 2.38 GiB
  * process 91769, its result number 1, at minute 3.3; before it: nothing

* `lib/Sema/SemaNVPTX.cpp`
  * start 1: end completed, began at minute 42.1 of the judgment, 89 s, peak 1.73 GiB
  * process 105824, its result number 1, at minute 43.6; before it: nothing

* `lib/ExtractAPI/APIIgnoresList.cpp`
  * start 1: end completed, began at minute 38.8 of the judgment, 26 s, peak 0.65 GiB
  * process 104469, its result number 1, at minute 39.3; before it: nothing

* `lib/Edit/Commit.cpp`
  * start 1: end completed, began at minute 23.6 of the judgment, 37 s, peak 0.85 GiB
  * process 98423, its result number 1, at minute 24.2; before it: nothing

* `unittests/CodeGen/BufferSourceTest.cpp`
  * start 1: end completed, began at minute 42.0 of the judgment, 161 s, peak 2.45 GiB
  * process 105726, its result number 1, at minute 44.6; before it: nothing

* `lib/Lex/HeaderMap.cpp`
  * start 1: end completed, began at minute 24.4 of the judgment, 21 s, peak 0.64 GiB
  * process 98652, its result number 1, at minute 24.8; before it: nothing

## Peak of the judging worker over the peak of the same unit in the plain map

the map: record map.9223372036854775808, number 8 of the maps (the estimate of 1242 of 1242 starts is 3.5 times its peak)
units 1242; median 3.07, 90th percentile 3.31, 99th 3.43, largest 3.50

| Unit | Ratio | Judgment, GiB | Plain map, GiB |
|---|---|---|---|
| `lib/Tooling/InterpolatingCompilationDatabase.cpp` | 3.50 | 0.89 | 0.25 |
| `lib/ARCMigrate/TransZeroOutPropsInDealloc.cpp` | 3.50 | 1.43 | 0.41 |
| `lib/AST/Interp/ByteCodeEmitter.cpp` | 3.48 | 1.14 | 0.33 |
| `lib/AST/Interp/Program.cpp` | 3.47 | 1.11 | 0.32 |
| `unittests/Format/ConfigParseTest.cpp` | 3.46 | 0.97 | 0.28 |
