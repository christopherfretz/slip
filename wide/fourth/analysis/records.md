| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 647 | 1242 | 39120 | 31.5 | 85 | 2.7 | 64 | 33 |
| 2 | survey, placements: discover | 11.7 | 168 | 1242 | 10331 | 8.3 | 22 | 2.7 | 64 | 958 |
| 3 | survey, placements: check | 14.6 | 165 | 1242 | 10092 | 8.1 | 23 | 2.8 | 64 | 1054 |
| 4 | survey, placements: rediscover | 17.3 | 26 | 176 | 1242 | 7.1 | 16 | 2.2 | 64 | 1062 |
| 5 | survey, with placements | 17.8 | 543 | 1242 | 33208 | 26.7 | 73 | 2.7 | 64 | 1067 |
| 6 | plan, placements: discover | 27.3 | 234 | 1242 | 14422 | 11.6 | 34 | 2.9 | 64 | 1306 |
| 7 | plan 1 | 31.2 | 649 | 1242 | 39595 | 31.9 | 94 | 2.9 | 64 | 1319 |
| 8 | plain map | 43.3 | 390 | 1242 | 21586 | 17.4 | 55 | 3.2 | 64 | 3983 |
| 9 | plan, placements: discover | 50.2 | 235 | 1242 | 14411 | 11.6 | 33 | 2.8 | 64 | 3968 |
| 10 | plan, placements: check | 54.1 | 148 | 1242 | 9060 | 7.3 | 20 | 2.7 | 64 | 3844 |
| 11 | plan 2 | 56.6 | 658 | 1242 | 39905 | 32.1 | 97 | 3.0 | 64 | 3785 |
| 12 | judgment 1 | 76.4 | 729 | 1242 | 17353 | 14.0 | 76 | 5.4 | 33 | 9617 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 72.0 | 44.4 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.3, 1.3 | {'completed': 1242} |
| 2 | survey, placements: discover | 64 | 64 | 72.0 | 17.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1242} |
| 3 | survey, placements: check | 64 | 64 | 72.0 | 16.2 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1242} |
| 4 | survey, placements: rediscover | 64 | 64 | 72.0 | 14.0 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 72.0 | 47.0 | 1242 | 1242 | 0 | 1 | 0.0 | 1.6, 1.5, 1.5, 1.5, 1.4 | {'completed': 1242} |
| 6 | plan, placements: discover | 64 | 64 | 72.0 | 27.5 | 1242 | 1242 | 0 | 1 | 0.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | {'completed': 1242} |
| 7 | plan 1 | 64 | 64 | 72.0 | 55.7 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 8 | plain map | 64 | 64 | 72.0 | 24.0 | 1242 | 1242 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.0 | {'completed': 1242} |
| 9 | plan, placements: discover | 64 | 64 | 72.0 | 29.7 | 1242 | 1242 | 0 | 1 | 0.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | {'completed': 1242} |
| 10 | plan, placements: check | 64 | 64 | 72.0 | 15.2 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.4, 0.4, 0.4 | {'completed': 1242} |
| 11 | plan 2 | 64 | 64 | 72.0 | 56.6 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 12 | judgment 1 | 64 | 33 | 72.0 | 12.5 | 1242 | 1242 | 0 | 1 | 0.0 | 2.0, 1.9, 1.6, 1.6, 1.5 | {'completed': 1242} |

1. survey (mean 31.5 s, slowest / mean 2.7):
   - 85 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 83 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 83 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 81 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 77 s `clang/lib/Interpreter/Interpreter.cpp`
   - 77 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 75 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 74 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 73 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 72 s `clang/lib/CodeGen/CGDecl.cpp`

2. survey, placements: discover (mean 8.3 s, slowest / mean 2.7):
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 19 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 19 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 19 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`

3. survey, placements: check (mean 8.1 s, slowest / mean 2.8):
   - 23 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 21 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 19 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 19 s `clang/lib/CodeGen/CGObjCGNU.cpp`
   - 18 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 18 s `clang/lib/Sema/SemaDeclAttr.cpp`

4. survey, placements: rediscover (mean 7.1 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`
   - 12 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 12 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 12 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`

5. survey, with placements (mean 26.7 s, slowest / mean 2.7):
   - 73 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 73 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 70 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 70 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 69 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 67 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 66 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 65 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 65 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 65 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`

6. plan, placements: discover (mean 11.6 s, slowest / mean 2.9):
   - 34 s `clang/lib/Sema/SemaExpr.cpp`
   - 31 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 30 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 30 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 30 s `clang/lib/CodeGen/CGDecl.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 29 s `clang/lib/Sema/SemaTemplate.cpp`
   - 29 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 29 s `clang/lib/CodeGen/CodeGenPGO.cpp`

7. plan 1 (mean 31.9 s, slowest / mean 2.9):
   - 94 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 89 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 85 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 84 s `clang/lib/Sema/SemaExpr.cpp`
   - 81 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 80 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 79 s `clang/lib/Sema/SemaConcept.cpp`
   - 78 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 78 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 77 s `clang/lib/CodeGen/CodeGenPGO.cpp`

8. plain map (mean 17.4 s, slowest / mean 3.2):
   - 55 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 52 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 52 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 48 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 46 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 44 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 44 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 43 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 42 s `clang/lib/Interpreter/Interpreter.cpp`
   - 42 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`

9. plan, placements: discover (mean 11.6 s, slowest / mean 2.8):
   - 33 s `clang/lib/Sema/SemaExpr.cpp`
   - 32 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 32 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 30 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 30 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 30 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 30 s `clang/lib/CodeGen/CGDecl.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 29 s `clang/lib/Sema/SemaTemplate.cpp`
   - 29 s `clang/lib/Frontend/CompilerInvocation.cpp`

10. plan, placements: check (mean 7.3 s, slowest / mean 2.7):
   - 20 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 20 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 20 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 19 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 18 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 18 s `clang/lib/Sema/SemaExpr.cpp`
   - 17 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 17 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 17 s `clang/lib/CodeGen/CGDecl.cpp`
   - 17 s `clang/lib/Interpreter/Interpreter.cpp`

11. plan 2 (mean 32.1 s, slowest / mean 3.0):
   - 97 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 90 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 85 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 84 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 83 s `clang/lib/Sema/SemaExpr.cpp`
   - 80 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 80 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 79 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 79 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 78 s `clang/unittests/AST/ASTImporterTest.cpp`

12. judgment 1 (mean 14.0 s, slowest / mean 5.4):
   - 76 s `clang/tools/clang-nvlink-wrapper/ClangNVLinkWrapper.cpp`
   - 75 s `clang/tools/clang-linker-wrapper/ClangLinkerWrapper.cpp`
   - 66 s `clang/lib/StaticAnalyzer/Core/CheckerHelpers.cpp`
   - 62 s `clang/lib/StaticAnalyzer/Core/DynamicType.cpp`
   - 60 s `clang/lib/CodeGen/PatternInit.cpp`
   - 60 s `clang/tools/libclang/Rewrite.cpp`
   - 58 s `clang/tools/clang-fuzzer/handle-llvm/handle_llvm.cpp`
   - 53 s `clang/lib/Interpreter/IncrementalExecutor.cpp`
   - 49 s `clang/lib/Tooling/Refactoring/Extract/Extract.cpp`
   - 48 s `clang/unittests/Format/TokenAnnotatorTest.cpp`
