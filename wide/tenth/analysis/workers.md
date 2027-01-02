## The worker processes of the judgment

results seen 1342, of 1342 readers; processes 1342; event losses 0
results a process, smallest 1, median 1, largest 1
starts that were not the first: 0


## Ten readers with a result, at random

* `lib/StaticAnalyzer/Checkers/TaintTesterChecker.cpp`
  * start 1: end completed, began at minute 40.4 of the judgment, 120 s, peak 1.75 GiB
  * process 168565, its result number 1, at minute 42.4; before it: nothing

* `lib/Frontend/CreateInvocationFromCommandLine.cpp`
  * start 1: end completed, began at minute 35.5 of the judgment, 89 s, peak 1.59 GiB
  * process 166943, its result number 1, at minute 37.0; before it: nothing

* `lib/AST/VTTBuilder.cpp`
  * start 1: end completed, began at minute 28.2 of the judgment, 35 s, peak 0.94 GiB
  * process 165458, its result number 1, at minute 28.7; before it: nothing

* `lib/StaticAnalyzer/Checkers/UnixAPIChecker.cpp`
  * start 1: end completed, began at minute 15.3 of the judgment, 122 s, peak 1.80 GiB
  * process 162302, its result number 1, at minute 17.3; before it: nothing

* `lib/Driver/Types.cpp`
  * start 1: end completed, began at minute 7.0 of the judgment, 28 s, peak 0.61 GiB
  * process 160590, its result number 1, at minute 7.5; before it: nothing

* `lib/Sema/SemaPPC.cpp`
  * start 1: end completed, began at minute 17.9 of the judgment, 103 s, peak 1.74 GiB
  * process 162919, its result number 1, at minute 19.6; before it: nothing

* `unittests/Driver/ToolChainTest.cpp`
  * start 1: end completed, began at minute 11.7 of the judgment, 105 s, peak 1.85 GiB
  * process 161556, its result number 1, at minute 13.4; before it: nothing

* `lib/AST/RecordLayout.cpp`
  * start 1: end completed, began at minute 36.3 of the judgment, 42 s, peak 0.99 GiB
  * process 167108, its result number 1, at minute 37.0; before it: nothing

* `lib/AST/DeclObjC.cpp`
  * start 1: end completed, began at minute 5.5 of the judgment, 33 s, peak 0.95 GiB
  * process 160336, its result number 1, at minute 6.1; before it: nothing

* `unittests/AST/ASTImporterTest.cpp`
  * start 1: end completed, began at minute 0.0 of the judgment, 274 s, peak 2.98 GiB
  * process 158796, its result number 1, at minute 4.6; before it: nothing
the map: record map.9223372036854775808, 1342 units; estimate over its peak, by start: smallest 3.25, median 3.25, largest 3.25
* 02:16:43 slip: [judgment 1] verify estimate: 2.60 times the map's peak after 32 jobs (was 2.60)
units 1342; median 3.04, 90th percentile 3.29, 99th 3.41, largest 3.46

| Unit | Ratio | Judgment, GiB | Plain map, GiB |
|---|---|---|---|
| `lib/AST/DeclCXX.cpp` | 3.46 | 1.17 | 0.34 |
| `lib/StaticAnalyzer/Core/RangedConstraintManager.cpp` | 3.45 | 1.23 | 0.36 |
| `lib/Analysis/Dominators.cpp` | 3.44 | 1.21 | 0.35 |
| `lib/Interpreter/Value.cpp` | 3.43 | 1.21 | 0.35 |
| `lib/Format/QualifierAlignmentFixer.cpp` | 3.43 | 0.99 | 0.29 |
