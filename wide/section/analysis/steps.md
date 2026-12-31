| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 196 | 305 | 10997 | 36.1 | 74 | 2.1 | 64 | 21 |
| 2 | survey, placements: discover | 3.4 | 56 | 305 | 3096 | 10.1 | 22 | 2.2 | 64 | 238 |
| 3 | survey, placements: check | 4.3 | 50 | 305 | 2805 | 9.2 | 20 | 2.2 | 64 | 239 |
| 4 | survey, placements: rediscover | 5.2 | 5 | 2 | 10 | 5.2 | 5 | 1.0 | 2 | 239 |
| 5 | survey, with placements | 5.3 | 156 | 305 | 8710 | 28.6 | 60 | 2.1 | 64 | 285 |
| 6 | plan, placements: discover | 8.0 | 73 | 305 | 4172 | 13.7 | 27 | 2.0 | 64 | 742 |
| 7 | plan, placements: check | 9.2 | 50 | 305 | 2857 | 9.4 | 20 | 2.2 | 64 | 742 |
| 8 | plan, placements: rediscover | 10.1 | 8 | 7 | 37 | 5.2 | 8 | 1.6 | 7 | 742 |
| 9 | plan 1 | 10.2 | 171 | 305 | 9675 | 31.7 | 65 | 2.0 | 64 | 743 |
| 10 | plain map | 13.5 | 128 | 305 | 7268 | 23.8 | 54 | 2.2 | 64 | 1065 |
| 11 | plan, placements: discover | 15.8 | 75 | 305 | 4184 | 13.7 | 27 | 2.0 | 64 | 1189 |
| 12 | plan, placements: check | 17.0 | 50 | 305 | 2852 | 9.4 | 20 | 2.2 | 64 | 1189 |
| 13 | plan, placements: rediscover | 17.9 | 9 | 7 | 37 | 5.2 | 9 | 1.7 | 7 | 1189 |
| 14 | plan 2 | 18.0 | 172 | 305 | 9632 | 31.6 | 68 | 2.2 | 64 | 1189 |
| 15 | judgment 1 | 23.0 | 1129 | 305 | 23388 | 76.7 | 168 | 2.2 | 64 | 1500 |
| 16 | judgment 2 | 42.9 | 630 | 305 | 22302 | 73.1 | 182 | 2.5 | 48 | 2233 |
| 17 | judgment 3 | 76.9 | 667 | 305 | 21169 | 69.4 | 156 | 2.2 | 40 | 3056 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 80.0 | 39.8 | 305 | 305 | 0 | 1 | 0.0 | 1.3, 1.2, 1.2, 1.2, 1.1 | {'completed': 305} |
| 2 | survey, placements: discover | 64 | 64 | 80.0 | 14.9 | 305 | 305 | 0 | 1 | 0.0 | 0.6, 0.6, 0.5, 0.5, 0.5 | {'completed': 305} |
| 3 | survey, placements: check | 64 | 64 | 80.0 | 13.3 | 305 | 305 | 0 | 1 | 0.0 | 0.4, 0.4, 0.4, 0.4, 0.4 | {'completed': 305} |
| 4 | survey, placements: rediscover | 64 | 2 | 80.0 | 0.7 | 2 | 2 | 0 | 1 | 0.0 | 0.4, 0.4 | {'completed': 2} |
| 5 | survey, with placements | 64 | 64 | 80.0 | 36.7 | 305 | 305 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.1 | {'completed': 305} |
| 6 | plan, placements: discover | 64 | 64 | 80.0 | 23.3 | 305 | 305 | 0 | 1 | 0.0 | 0.8, 0.8, 0.8, 0.7, 0.7 | {'completed': 305} |
| 7 | plan, placements: check | 64 | 64 | 80.0 | 13.7 | 305 | 305 | 0 | 1 | 0.0 | 0.8, 0.8, 0.8, 0.8, 0.8 | {'completed': 305} |
| 8 | plan, placements: rediscover | 64 | 7 | 80.0 | 1.9 | 7 | 7 | 0 | 1 | 0.0 | 0.6, 0.5, 0.4, 0.4, 0.4 | {'completed': 7} |
| 9 | plan 1 | 64 | 64 | 80.0 | 41.4 | 305 | 305 | 0 | 1 | 0.0 | 1.4, 1.3, 1.3, 1.2, 1.2 | {'completed': 305} |
| 10 | plain map | 64 | 64 | 80.0 | 28.7 | 305 | 305 | 0 | 1 | 0.0 | 1.1, 1.1, 1.1, 1.1, 1.0 | {'completed': 305} |
| 11 | plan, placements: discover | 64 | 64 | 80.0 | 23.5 | 305 | 305 | 0 | 1 | 0.0 | 1.2, 1.2, 1.2, 1.2, 1.2 | {'completed': 305} |
| 12 | plan, placements: check | 64 | 64 | 80.0 | 13.9 | 305 | 305 | 0 | 1 | 0.0 | 1.2, 1.2, 0.4, 0.4, 0.4 | {'completed': 305} |
| 13 | plan, placements: rediscover | 64 | 7 | 80.0 | 2.0 | 7 | 7 | 0 | 1 | 0.0 | 0.6, 0.5, 0.4, 0.4, 0.4 | {'completed': 7} |
| 14 | plan 2 | 64 | 64 | 80.0 | 42.9 | 305 | 305 | 0 | 1 | 0.0 | 1.4, 1.3, 1.3, 1.3, 1.2 | {'completed': 305} |
| 15 | judgment 1 | 64 | 64 | 80.0 | 80.1 | 305 | 354 | 35 | 4 | 22.8 | 2.9, 2.8, 2.6, 2.5, 2.5 | {'completed': 305, 'killed_memory': 49} |
| 16 | judgment 2 | 64 | 48 | 80.0 | 61.9 | 305 | 305 | 0 | 1 | 0.0 | 3.0, 2.8, 2.7, 2.6, 2.6 | {'completed': 305} |
| 17 | judgment 3 | 64 | 40 | 80.0 | 52.9 | 305 | 305 | 0 | 1 | 0.0 | 3.0, 2.8, 2.7, 2.6, 2.6 | {'completed': 305} |

1. survey (mean 36.1 s, slowest / mean 2.1):
   - 74 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 69 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 64 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 61 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 61 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 60 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 60 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 59 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 59 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`
   - 58 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`

2. survey, placements: discover (mean 10.1 s, slowest / mean 2.2):
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 18 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 18 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 17 s `clang/unittests/Analysis/FlowSensitive/LoggerTest.cpp`
   - 17 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 17 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 17 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`
   - 16 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/RecordOpsTest.cpp`
   - 16 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`

3. survey, placements: check (mean 9.2 s, slowest / mean 2.2):
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 17 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp`
   - 15 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 15 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`

4. survey, placements: rediscover (mean 5.2 s, slowest / mean 1.0):
   - 5 s `clang/lib/StaticAnalyzer/Checkers/VLASizeChecker.cpp`
   - 5 s `clang/lib/StaticAnalyzer/Checkers/CastSizeChecker.cpp`

5. survey, with placements (mean 28.6 s, slowest / mean 2.1):
   - 60 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 51 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 50 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 49 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 49 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 48 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 48 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 47 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 47 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`
   - 46 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`

6. plan, placements: discover (mean 13.7 s, slowest / mean 2.0):
   - 27 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 22 s `clang/unittests/StaticAnalyzer/SValTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 21 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`
   - 21 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 21 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TestingSupport.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp`

7. plan, placements: check (mean 9.4 s, slowest / mean 2.2):
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 18 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 17 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 17 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 15 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/LoggerTest.cpp`

8. plan, placements: rediscover (mean 5.2 s, slowest / mean 1.6):
   - 8 s `clang/lib/StaticAnalyzer/Core/BugSuppression.cpp`
   - 7 s `clang/lib/Analysis/ThreadSafety.cpp`
   - 6 s `clang/lib/StaticAnalyzer/Core/WorkList.cpp`
   - 6 s `clang/lib/StaticAnalyzer/Frontend/CheckerRegistry.cpp`
   - 5 s `clang/lib/StaticAnalyzer/Core/CheckerRegistryData.cpp`
   - 4 s `clang/lib/StaticAnalyzer/Checkers/WebKit/PtrTypesSemantics.cpp`
   - 1 s `clang/lib/StaticAnalyzer/Core/BlockCounter.cpp`

9. plan 1 (mean 31.7 s, slowest / mean 2.0):
   - 65 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 56 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 54 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 54 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 53 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 52 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 51 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 51 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`
   - 51 s `clang/unittests/Analysis/FlowSensitive/LoggerTest.cpp`
   - 50 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`

10. plain map (mean 23.8 s, slowest / mean 2.2):
   - 54 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 44 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 41 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 40 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 40 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 40 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 40 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 39 s `clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp`
   - 39 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 39 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`

11. plan, placements: discover (mean 13.7 s, slowest / mean 2.0):
   - 27 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 24 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 23 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 22 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`
   - 22 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 22 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`
   - 22 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TestingSupport.cpp`

12. plan, placements: check (mean 9.4 s, slowest / mean 2.2):
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 18 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 16 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/LoggerTest.cpp`
   - 15 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 15 s `clang/unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp`

13. plan, placements: rediscover (mean 5.2 s, slowest / mean 1.7):
   - 9 s `clang/lib/StaticAnalyzer/Core/BugSuppression.cpp`
   - 6 s `clang/lib/Analysis/ThreadSafety.cpp`
   - 6 s `clang/lib/StaticAnalyzer/Core/WorkList.cpp`
   - 5 s `clang/lib/StaticAnalyzer/Frontend/CheckerRegistry.cpp`
   - 5 s `clang/lib/StaticAnalyzer/Core/CheckerRegistryData.cpp`
   - 4 s `clang/lib/StaticAnalyzer/Checkers/WebKit/PtrTypesSemantics.cpp`
   - 1 s `clang/lib/StaticAnalyzer/Core/BlockCounter.cpp`

14. plan 2 (mean 31.6 s, slowest / mean 2.2):
   - 68 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 56 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 54 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 53 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 52 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 52 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 51 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 51 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 51 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 50 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`

15. judgment 1 (mean 76.7 s, slowest / mean 2.2):
   - 168 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 153 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 143 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 143 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 142 s `clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp`
   - 142 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 141 s `clang/unittests/StaticAnalyzer/StoreTest.cpp`
   - 140 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`
   - 139 s `clang/unittests/Analysis/FlowSensitive/RecordOpsTest.cpp`
   - 138 s `clang/unittests/StaticAnalyzer/SValTest.cpp`

16. judgment 2 (mean 73.1 s, slowest / mean 2.5):
   - 182 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 160 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 145 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 143 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 138 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 135 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 126 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 125 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 123 s `clang/unittests/Analysis/FlowSensitive/TransferBranchTest.cpp`
   - 121 s `clang/lib/StaticAnalyzer/Frontend/AnalysisConsumer.cpp`

17. judgment 3 (mean 69.4 s, slowest / mean 2.2):
   - 156 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 147 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 128 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 128 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 124 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 122 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 116 s `clang/unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp`
   - 114 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 113 s `clang/unittests/StaticAnalyzer/CallDescriptionTest.cpp`
   - 113 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
