| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 646 | 1242 | 39457 | 31.8 | 86 | 2.7 | 64 | 34 |
| 2 | survey, placements: discover | 11.7 | 171 | 1242 | 10471 | 8.4 | 29 | 3.4 | 64 | 959 |
| 3 | survey, placements: check | 14.6 | 165 | 1242 | 10118 | 8.1 | 22 | 2.6 | 64 | 1054 |
| 4 | survey, placements: rediscover | 17.3 | 27 | 176 | 1257 | 7.1 | 15 | 2.1 | 64 | 1062 |
| 5 | survey, with placements | 17.8 | 547 | 1242 | 33330 | 26.8 | 80 | 3.0 | 64 | 1067 |
| 6 | plan, placements: discover | 27.4 | 224 | 1242 | 13685 | 11.0 | 33 | 3.0 | 64 | 1303 |
| 7 | plan 1 | 31.1 | 638 | 1242 | 38878 | 31.3 | 95 | 3.0 | 64 | 1319 |
| 8 | plain map | 43.0 | 399 | 1242 | 22146 | 17.8 | 58 | 3.3 | 64 | 3871 |
| 9 | plan, placements: discover | 50.1 | 227 | 1242 | 13878 | 11.2 | 30 | 2.7 | 64 | 3322 |
| 10 | plan, placements: check | 53.8 | 149 | 1242 | 9139 | 7.4 | 21 | 2.9 | 64 | 3322 |
| 11 | plan 2 | 56.3 | 653 | 1242 | 39638 | 31.9 | 108 | 3.4 | 64 | 3260 |
| 12 | judgment 1 | 76.2 | 2932 | 1242 | 56849 | 45.8 | 268 | 5.8 | 26 | 8754 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 72.0 | 44.8 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.4, 1.4 | {'completed': 1242} |
| 2 | survey, placements: discover | 64 | 64 | 72.0 | 16.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1242} |
| 3 | survey, placements: check | 64 | 64 | 72.0 | 16.3 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1242} |
| 4 | survey, placements: rediscover | 64 | 64 | 72.0 | 13.8 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 72.0 | 46.1 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.5, 1.5, 1.4, 1.4 | {'completed': 1242} |
| 6 | plan, placements: discover | 64 | 64 | 72.0 | 22.7 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.8, 0.8, 0.8, 0.8 | {'completed': 1242} |
| 7 | plan 1 | 64 | 64 | 72.0 | 50.8 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 8 | plain map | 64 | 64 | 72.0 | 26.7 | 1242 | 1242 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.0 | {'completed': 1242} |
| 9 | plan, placements: discover | 64 | 64 | 72.0 | 24.6 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.8, 0.8, 0.8, 0.8 | {'completed': 1242} |
| 10 | plan, placements: check | 64 | 64 | 72.0 | 15.1 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.4, 0.4, 0.4 | {'completed': 1242} |
| 11 | plan 2 | 64 | 64 | 72.0 | 50.3 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 12 | judgment 1 | 64 | 26 | 72.0 | 28.3 | 1242 | 1242 | 0 | 1 | 15.7 | 3.3, 3.3, 3.2, 3.1, 2.9 | {'completed': 938, 'cancelled': 304} |

1. survey (mean 31.8 s, slowest / mean 2.7):
   - 86 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 86 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 85 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 84 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 83 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 81 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 79 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 76 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 75 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 74 s `clang/unittests/Interpreter/InterpreterTest.cpp`

2. survey, placements: discover (mean 8.4 s, slowest / mean 3.4):
   - 29 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 24 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 23 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 23 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/unittests/Tooling/Syntax/TokensTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 21 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 21 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`

3. survey, placements: check (mean 8.1 s, slowest / mean 2.6):
   - 22 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 20 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 19 s `clang/lib/Interpreter/Interpreter.cpp`

4. survey, placements: rediscover (mean 7.1 s, slowest / mean 2.1):
   - 15 s `clang/lib/Sema/SemaConcept.cpp`
   - 14 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 13 s `clang/lib/Parse/ParseCXXInlineMethods.cpp`
   - 13 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Core/ExprEngine.cpp`
   - 12 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 12 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 12 s `clang/unittests/AST/RecursiveASTVisitorTest.cpp`

5. survey, with placements (mean 26.8 s, slowest / mean 3.0):
   - 80 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 75 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 72 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 67 s `clang/lib/Sema/SemaExpr.cpp`
   - 67 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 67 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 66 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 64 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 64 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 63 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`

6. plan, placements: discover (mean 11.0 s, slowest / mean 3.0):
   - 33 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 32 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 30 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 30 s `clang/lib/CodeGen/CGRecordLayoutBuilder.cpp`
   - 29 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 28 s `clang/lib/Sema/SemaExpr.cpp`
   - 28 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 27 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 27 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 27 s `clang/lib/CodeGen/CodeGenModule.cpp`

7. plan 1 (mean 31.3 s, slowest / mean 3.0):
   - 95 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 83 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 83 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 79 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 79 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 78 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 78 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 76 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 74 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 74 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`

8. plain map (mean 17.8 s, slowest / mean 3.3):
   - 58 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 58 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 52 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 49 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 49 s `clang/lib/Interpreter/Interpreter.cpp`
   - 46 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 44 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 43 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 42 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 42 s `clang/lib/CodeGen/CodeGenPGO.cpp`

9. plan, placements: discover (mean 11.2 s, slowest / mean 2.7):
   - 30 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 30 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 29 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 28 s `clang/lib/Sema/SemaExpr.cpp`
   - 27 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 26 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 25 s `clang/lib/Sema/SemaOpenMP.cpp`

10. plan, placements: check (mean 7.4 s, slowest / mean 2.9):
   - 21 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 20 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 20 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 20 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 19 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 19 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 18 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 18 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 18 s `clang/lib/Sema/SemaExpr.cpp`
   - 18 s `clang/lib/Sema/SemaDecl.cpp`

11. plan 2 (mean 31.9 s, slowest / mean 3.4):
   - 108 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 90 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 87 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 83 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 82 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 81 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 80 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 79 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 79 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 76 s `clang/lib/CodeGen/CodeGenPGO.cpp`

12. judgment 1 (mean 45.8 s, slowest / mean 5.8):
   - 268 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 210 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 198 s `clang/lib/Sema/SemaExpr.cpp`
   - 193 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 184 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 181 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 164 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 161 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 160 s `clang/lib/Sema/SemaTemplate.cpp`
   - 156 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
