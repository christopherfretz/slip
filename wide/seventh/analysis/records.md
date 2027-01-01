| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 643 | 1242 | 39552 | 31.8 | 90 | 2.8 | 64 | 33 |
| 2 | survey, placements: discover | 11.7 | 171 | 1242 | 10506 | 8.5 | 22 | 2.6 | 64 | 958 |
| 3 | survey, placements: check | 14.5 | 166 | 1242 | 10180 | 8.2 | 24 | 2.9 | 64 | 1053 |
| 4 | survey, placements: rediscover | 17.3 | 27 | 176 | 1259 | 7.2 | 15 | 2.1 | 64 | 1061 |
| 5 | survey, with placements | 17.8 | 544 | 1242 | 33335 | 26.8 | 78 | 2.9 | 64 | 1066 |
| 6 | plan, placements: discover | 27.3 | 224 | 1242 | 13753 | 11.1 | 30 | 2.7 | 64 | 1304 |
| 7 | plan 1 | 31.1 | 630 | 1242 | 38598 | 31.1 | 85 | 2.7 | 64 | 1317 |
| 8 | plain map | 42.7 | 382 | 1242 | 23480 | 18.9 | 60 | 3.2 | 64 | 3913 |
| 9 | judgment 1 | 49.7 | 2742 | 1242 | 107716 | 86.7 | 352 | 4.1 | 48 | 7162 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 88.0 | 45.1 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.4, 1.3 | {'completed': 1242} |
| 2 | survey, placements: discover | 64 | 64 | 88.0 | 18.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1242} |
| 3 | survey, placements: check | 64 | 64 | 88.0 | 16.3 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1242} |
| 4 | survey, placements: rediscover | 64 | 64 | 88.0 | 13.8 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 88.0 | 46.7 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.5, 1.5, 1.4, 1.4 | {'completed': 1242} |
| 6 | plan, placements: discover | 64 | 64 | 88.0 | 23.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.8, 0.8, 0.8, 0.8 | {'completed': 1242} |
| 7 | plan 1 | 64 | 64 | 88.0 | 50.5 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 8 | plain map | 64 | 64 | 88.0 | 31.6 | 1242 | 1242 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.0 | {'completed': 1242} |
| 9 | judgment 1 | 64 | 48 | 88.0 | 51.0 | 1242 | 1242 | 0 | 1 | 0.0 | 3.3, 3.3, 3.2, 3.2, 3.0 | {'completed': 1242} |

1. survey (mean 31.8 s, slowest / mean 2.8):
   - 90 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 89 s `clang/lib/Interpreter/Interpreter.cpp`
   - 86 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 84 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 84 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 80 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 79 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 76 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 75 s `clang/lib/Sema/SemaExpr.cpp`
   - 74 s `clang/lib/CodeGen/CGDebugInfo.cpp`

2. survey, placements: discover (mean 8.5 s, slowest / mean 2.6):
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 19 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 19 s `clang/lib/CodeGen/CGDebugInfo.cpp`

3. survey, placements: check (mean 8.2 s, slowest / mean 2.9):
   - 24 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 21 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 20 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 19 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 19 s `clang/lib/CodeGen/BackendUtil.cpp`

4. survey, placements: rediscover (mean 7.2 s, slowest / mean 2.1):
   - 15 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 13 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 12 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 12 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 12 s `clang/unittests/AST/RecursiveASTVisitorTest.cpp`

5. survey, with placements (mean 26.8 s, slowest / mean 2.9):
   - 78 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 75 s `clang/lib/Sema/SemaExpr.cpp`
   - 75 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 74 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 72 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 69 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 68 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 68 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 66 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 66 s `clang/lib/CodeGen/CodeGenPGO.cpp`

6. plan, placements: discover (mean 11.1 s, slowest / mean 2.7):
   - 30 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 30 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 29 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 29 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 29 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 29 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 28 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 28 s `clang/lib/Sema/SemaExpr.cpp`
   - 27 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 26 s `clang/lib/Frontend/CompilerInvocation.cpp`

7. plan 1 (mean 31.1 s, slowest / mean 2.7):
   - 85 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 84 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 80 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 78 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 76 s `clang/lib/Sema/SemaExpr.cpp`
   - 76 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 76 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 75 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 74 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 73 s `clang/lib/CodeGen/CodeGenPGO.cpp`

8. plain map (mean 18.9 s, slowest / mean 3.2):
   - 60 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 59 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 53 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 49 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 48 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 48 s `clang/lib/Interpreter/Interpreter.cpp`
   - 48 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 47 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 46 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 46 s `clang/lib/Sema/SemaExpr.cpp`

9. judgment 1 (mean 86.7 s, slowest / mean 4.1):
   - 352 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 261 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 244 s `clang/lib/Sema/SemaExpr.cpp`
   - 242 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 240 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 239 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 236 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 236 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 232 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 232 s `clang/unittests/AST/ASTImporterTest.cpp`
