## The worker processes of the judgment

results seen 1242, of 1242 readers; processes 1242; event losses 0
results a process, smallest 1, median 1, largest 1
starts that were not the first: 0


## Ten readers with a result, at random

* `lib/Tooling/InterpolatingCompilationDatabase.cpp`
  * start 1: end completed, began at minute 15.4 of the judgment, 36 s, peak 0.89 GiB
  * process 129344, its result number 1, at minute 16.0; before it: nothing

* `lib/Analysis/ThreadSafety.cpp`
  * start 1: end completed, began at minute 5.7 of the judgment, 64 s, peak 1.38 GiB
  * process 125785, its result number 1, at minute 6.7; before it: nothing

* `lib/CodeGen/CGOpenMPRuntimeGPU.cpp`
  * start 1: end completed, began at minute 5.8 of the judgment, 153 s, peak 2.34 GiB
  * process 125821, its result number 1, at minute 8.3; before it: nothing

* `lib/Frontend/VerifyDiagnosticConsumer.cpp`
  * start 1: end completed, began at minute 10.2 of the judgment, 46 s, peak 1.03 GiB
  * process 127392, its result number 1, at minute 11.0; before it: nothing

* `unittests/Lex/PPCallbacksTest.cpp`
  * start 1: end completed, began at minute 16.4 of the judgment, 134 s, peak 2.08 GiB
  * process 129700, its result number 1, at minute 18.7; before it: nothing

* `tools/amdgpu-arch/AMDGPUArchByHIP.cpp`
  * start 1: end completed, began at minute 9.8 of the judgment, 13 s, peak 0.35 GiB
  * process 127238, its result number 1, at minute 10.0; before it: nothing

* `unittests/StaticAnalyzer/Z3CrosscheckOracleTest.cpp`
  * start 1: end completed, began at minute 30.0 of the judgment, 69 s, peak 1.34 GiB
  * process 135425, its result number 1, at minute 31.2; before it: nothing

* `lib/AST/ASTImporter.cpp`
  * start 1: end completed, began at minute 0.0 of the judgment, 104 s, peak 1.59 GiB
  * process 123327, its result number 1, at minute 1.7; before it: nothing

* `lib/ExtractAPI/APIIgnoresList.cpp`
  * start 1: end completed, began at minute 37.5 of the judgment, 28 s, peak 0.65 GiB
  * process 138150, its result number 1, at minute 37.9; before it: nothing

* `lib/Basic/TokenKinds.cpp`
  * start 1: end completed, began at minute 2.7 of the judgment, 5 s, peak 0.14 GiB
  * process 124777, its result number 1, at minute 2.8; before it: nothing
the map: record map.9223372036854775808, 1242 units; estimate over its peak, by start: smallest 3.25, median 3.25, largest 3.25
* 23:03:01 slip: [judgment 1] verify estimate: 2.60 times the map's peak after 32 jobs (was 2.60)
units 1242; median 3.07, 90th percentile 3.30, 99th 3.43, largest 3.49

| Unit | Ratio | Judgment, GiB | Plain map, GiB |
|---|---|---|---|
| `lib/AST/ODRHash.cpp` | 3.49 | 1.17 | 0.33 |
| `lib/ARCMigrate/TransZeroOutPropsInDealloc.cpp` | 3.47 | 1.42 | 0.41 |
| `lib/AST/Interp/ByteCodeEmitter.cpp` | 3.47 | 1.13 | 0.33 |
| `lib/Tooling/InterpolatingCompilationDatabase.cpp` | 3.46 | 0.89 | 0.26 |
| `lib/Format/QualifierAlignmentFixer.cpp` | 3.45 | 0.99 | 0.29 |
