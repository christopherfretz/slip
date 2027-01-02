| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 665 | 1342 | 41035 | 30.6 | 89 | 2.9 | 64 | 35 |
| 2 | survey, placements: discover | 12.1 | 174 | 1342 | 10799 | 8.0 | 23 | 2.8 | 64 | 972 |
| 3 | survey, placements: check | 15.0 | 170 | 1342 | 10550 | 7.9 | 22 | 2.8 | 64 | 1072 |
| 4 | survey, placements: rediscover | 17.8 | 27 | 176 | 1266 | 7.2 | 16 | 2.2 | 64 | 1080 |
| 5 | survey, with placements | 18.3 | 563 | 1342 | 34624 | 25.8 | 78 | 3.0 | 64 | 1081 |
| 6 | plan, placements: discover | 28.2 | 233 | 1342 | 14399 | 10.7 | 30 | 2.8 | 64 | 1330 |
| 7 | plan 1 | 32.1 | 653 | 1342 | 40220 | 30.0 | 87 | 2.9 | 64 | 1351 |
| 8 | plain map | 44.2 | 393 | 1342 | 24424 | 18.2 | 59 | 3.2 | 64 | 3826 |
| 9 | judgment 1 | 51.2 | 2699 | 1342 | 115416 | 86.0 | 373 | 4.3 | 56 | 7012 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 88.0 | 44.3 | 1342 | 1342 | 0 | 1 | 0.0 | 1.5, 1.5, 1.4, 1.4, 1.3 | {'completed': 1342} |
| 2 | survey, placements: discover | 64 | 64 | 88.0 | 18.4 | 1342 | 1342 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1342} |
| 3 | survey, placements: check | 64 | 64 | 88.0 | 16.5 | 1342 | 1342 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1342} |
| 4 | survey, placements: rediscover | 64 | 64 | 88.0 | 13.8 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 88.0 | 47.0 | 1342 | 1342 | 0 | 1 | 0.0 | 1.6, 1.5, 1.5, 1.5, 1.4 | {'completed': 1342} |
| 6 | plan, placements: discover | 64 | 64 | 88.0 | 23.5 | 1342 | 1342 | 0 | 1 | 0.0 | 0.9, 0.8, 0.8, 0.8, 0.8 | {'completed': 1342} |
| 7 | plan 1 | 64 | 64 | 88.0 | 53.1 | 1342 | 1342 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1342} |
| 8 | plain map | 64 | 64 | 88.0 | 32.6 | 1342 | 1342 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.1 | {'completed': 1342} |
| 9 | judgment 1 | 64 | 56 | 88.0 | 54.4 | 1342 | 1342 | 0 | 1 | 0.0 | 3.3, 3.3, 3.2, 3.2, 3.1 | {'completed': 1342} |

1. survey (mean 30.6 s, slowest / mean 2.9):
   - 89 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 89 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 84 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 83 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 82 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 80 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 78 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 76 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 76 s `clang/lib/Interpreter/Interpreter.cpp`
   - 75 s `clang/lib/Sema/SemaDeclCXX.cpp`

2. survey, placements: discover (mean 8.0 s, slowest / mean 2.8):
   - 23 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 22 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 20 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`

3. survey, placements: check (mean 7.9 s, slowest / mean 2.8):
   - 22 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 21 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 20 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 19 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 18 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 18 s `clang/lib/Interpreter/Interpreter.cpp`

4. survey, placements: rediscover (mean 7.2 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 12 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Checkers/SmartPtrModeling.cpp`
   - 12 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 12 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`

5. survey, with placements (mean 25.8 s, slowest / mean 3.0):
   - 78 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 74 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 73 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 73 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 69 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 68 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 68 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 68 s `clang/lib/Sema/SemaExpr.cpp`
   - 66 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 66 s `clang/unittests/AST/ASTImporterTest.cpp`

6. plan, placements: discover (mean 10.7 s, slowest / mean 2.8):
   - 30 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 30 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 30 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 29 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 29 s `clang/lib/Sema/SemaExpr.cpp`
   - 28 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 28 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 27 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 27 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 26 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`

7. plan 1 (mean 30.0 s, slowest / mean 2.9):
   - 87 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 86 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 80 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 78 s `clang/lib/Sema/SemaExpr.cpp`
   - 77 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 77 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 77 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 76 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 75 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 75 s `clang/unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp`

8. plain map (mean 18.2 s, slowest / mean 3.2):
   - 59 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 57 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 54 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 51 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 51 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 50 s `clang/lib/Interpreter/Interpreter.cpp`
   - 50 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 48 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 48 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 47 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`

9. judgment 1 (mean 86.0 s, slowest / mean 4.3):
   - 373 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 296 s `clang/lib/Sema/SemaExpr.cpp`
   - 279 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 274 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 267 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 262 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 254 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 252 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 251 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 247 s `clang/lib/Sema/SemaOpenMP.cpp`
