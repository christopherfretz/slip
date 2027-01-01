| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 644 | 1242 | 39612 | 31.9 | 93 | 2.9 | 64 | 34 |
| 2 | survey, placements: discover | 11.7 | 172 | 1242 | 10587 | 8.5 | 23 | 2.8 | 64 | 958 |
| 3 | survey, placements: check | 14.6 | 175 | 1242 | 10751 | 8.7 | 23 | 2.7 | 64 | 1054 |
| 4 | survey, placements: rediscover | 17.5 | 26 | 176 | 1258 | 7.1 | 16 | 2.2 | 64 | 1062 |
| 5 | survey, with placements | 17.9 | 547 | 1242 | 33471 | 26.9 | 80 | 3.0 | 64 | 1066 |
| 6 | plan, placements: discover | 27.6 | 228 | 1242 | 13992 | 11.3 | 30 | 2.7 | 64 | 1307 |
| 7 | plan 1 | 31.4 | 646 | 1242 | 39387 | 31.7 | 88 | 2.8 | 64 | 1329 |
| 8 | plain map | 43.3 | 393 | 1242 | 24213 | 19.5 | 67 | 3.4 | 64 | 3759 |
| 9 | judgment 1 | 50.4 | 2716 | 1242 | 106736 | 85.9 | 364 | 4.2 | 47 | 6992 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 88.0 | 44.6 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.4, 1.3 | {'completed': 1242} |
| 2 | survey, placements: discover | 64 | 64 | 88.0 | 17.8 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1242} |
| 3 | survey, placements: check | 64 | 64 | 88.0 | 16.4 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1242} |
| 4 | survey, placements: rediscover | 64 | 64 | 88.0 | 14.0 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 88.0 | 46.9 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.5, 1.5, 1.4, 1.4 | {'completed': 1242} |
| 6 | plan, placements: discover | 64 | 64 | 88.0 | 23.2 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.8, 0.8, 0.8, 0.8 | {'completed': 1242} |
| 7 | plan 1 | 64 | 64 | 88.0 | 53.8 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 8 | plain map | 64 | 64 | 88.0 | 30.9 | 1242 | 1242 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.1 | {'completed': 1242} |
| 9 | judgment 1 | 64 | 47 | 88.0 | 51.4 | 1242 | 1242 | 0 | 1 | 0.0 | 3.3, 3.3, 3.2, 3.2, 3.0 | {'completed': 1242} |

1. survey (mean 31.9 s, slowest / mean 2.9):
   - 93 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 84 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 83 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 81 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 80 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 80 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 78 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 78 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 77 s `clang/lib/Interpreter/Interpreter.cpp`
   - 74 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`

2. survey, placements: discover (mean 8.5 s, slowest / mean 2.8):
   - 23 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 23 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 23 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/lib/Interpreter/Interpreter.cpp`
   - 20 s `clang/lib/Serialization/ASTWriter.cpp`

3. survey, placements: check (mean 8.7 s, slowest / mean 2.7):
   - 23 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 23 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 23 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 23 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 20 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 20 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/lib/Interpreter/Interpreter.cpp`

4. survey, placements: rediscover (mean 7.1 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 12 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 12 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 12 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 11 s `clang/lib/Parse/ParseCXXInlineMethods.cpp`

5. survey, with placements (mean 26.9 s, slowest / mean 3.0):
   - 80 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 73 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 73 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 71 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 68 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 66 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 66 s `clang/lib/Sema/SemaExpr.cpp`
   - 65 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 65 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 64 s `clang/lib/CodeGen/CGDebugInfo.cpp`

6. plan, placements: discover (mean 11.3 s, slowest / mean 2.7):
   - 30 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 30 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 30 s `clang/lib/Sema/SemaExpr.cpp`
   - 29 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 29 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 28 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 28 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 28 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 28 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 27 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`

7. plan 1 (mean 31.7 s, slowest / mean 2.8):
   - 88 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 88 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 85 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 80 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 78 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 75 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 75 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 74 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 74 s `clang/lib/Sema/SemaExpr.cpp`
   - 73 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`

8. plain map (mean 19.5 s, slowest / mean 3.4):
   - 67 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 57 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 56 s `clang/lib/Interpreter/Interpreter.cpp`
   - 56 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 54 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 52 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 51 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 50 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 49 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 49 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`

9. judgment 1 (mean 85.9 s, slowest / mean 4.2):
   - 364 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 262 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 259 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 252 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 251 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 245 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 239 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 236 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 224 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 219 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
