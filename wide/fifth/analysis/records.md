| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 676 | 1242 | 41424 | 33.4 | 92 | 2.7 | 64 | 33 |
| 2 | survey, placements: discover | 12.2 | 177 | 1242 | 10848 | 8.7 | 24 | 2.7 | 64 | 954 |
| 3 | survey, placements: check | 15.2 | 172 | 1242 | 10463 | 8.4 | 24 | 2.8 | 64 | 1048 |
| 4 | survey, placements: rediscover | 18.0 | 27 | 176 | 1300 | 7.4 | 16 | 2.2 | 64 | 1056 |
| 5 | survey, with placements | 18.5 | 557 | 1242 | 34098 | 27.5 | 78 | 2.8 | 64 | 1056 |
| 6 | plan, placements: discover | 28.3 | 242 | 1242 | 14835 | 11.9 | 35 | 3.0 | 64 | 1285 |
| 7 | plan 1 | 32.3 | 675 | 1242 | 41262 | 33.2 | 96 | 2.9 | 64 | 1308 |
| 8 | plain map | 44.8 | 406 | 1242 | 22502 | 18.1 | 57 | 3.2 | 64 | 4019 |
| 9 | plan, placements: discover | 52.0 | 241 | 1242 | 14775 | 11.9 | 36 | 3.0 | 64 | 3873 |
| 10 | plan, placements: check | 56.1 | 154 | 1242 | 9441 | 7.6 | 21 | 2.8 | 64 | 3813 |
| 11 | plan 2 | 58.6 | 687 | 1242 | 41901 | 33.7 | 97 | 2.9 | 64 | 3697 |
| 12 | judgment 1 | 79.2 | 1725 | 1242 | 37270 | 30.0 | 193 | 6.4 | 35 | 9504 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 72.0 | 44.9 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.4, 1.4 | {'completed': 1242} |
| 2 | survey, placements: discover | 64 | 64 | 72.0 | 17.4 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1242} |
| 3 | survey, placements: check | 64 | 64 | 72.0 | 16.1 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1242} |
| 4 | survey, placements: rediscover | 64 | 64 | 72.0 | 13.8 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 72.0 | 46.8 | 1242 | 1242 | 0 | 1 | 0.0 | 1.6, 1.5, 1.5, 1.4, 1.4 | {'completed': 1242} |
| 6 | plan, placements: discover | 64 | 64 | 72.0 | 27.5 | 1242 | 1242 | 0 | 1 | 0.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | {'completed': 1242} |
| 7 | plan 1 | 64 | 64 | 72.0 | 55.5 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 8 | plain map | 64 | 64 | 72.0 | 26.7 | 1242 | 1242 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.1 | {'completed': 1242} |
| 9 | plan, placements: discover | 64 | 64 | 72.0 | 29.4 | 1242 | 1242 | 0 | 1 | 0.0 | 1.0, 0.9, 0.9, 0.9, 0.8 | {'completed': 1242} |
| 10 | plan, placements: check | 64 | 64 | 72.0 | 15.4 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.4, 0.4, 0.4 | {'completed': 1242} |
| 11 | plan 2 | 64 | 64 | 72.0 | 56.8 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 12 | judgment 1 | 64 | 35 | 72.0 | 24.7 | 1242 | 1242 | 0 | 1 | 0.0 | 3.0, 2.8, 2.7, 2.5, 2.5 | {'completed': 1242} |

1. survey (mean 33.4 s, slowest / mean 2.7):
   - 92 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 90 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 86 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 84 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 81 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 81 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 79 s `clang/lib/Interpreter/Interpreter.cpp`
   - 76 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 76 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 76 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`

2. survey, placements: discover (mean 8.7 s, slowest / mean 2.7):
   - 24 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 23 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 23 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 22 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 20 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 20 s `clang/lib/CodeGen/CodeGenPGO.cpp`

3. survey, placements: check (mean 8.4 s, slowest / mean 2.8):
   - 24 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 23 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 23 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 22 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 20 s `clang/lib/CodeGen/CGStmtOpenMP.cpp`
   - 19 s `clang/lib/Sema/SemaExpr.cpp`

4. survey, placements: rediscover (mean 7.4 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 13 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 13 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 12 s `clang/unittests/AST/RecursiveASTVisitorTest.cpp`
   - 12 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Checkers/CastValueChecker.cpp`

5. survey, with placements (mean 27.5 s, slowest / mean 2.8):
   - 78 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 78 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 74 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 72 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 71 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 71 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 70 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 69 s `clang/lib/Sema/SemaExpr.cpp`
   - 68 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 68 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`

6. plan, placements: discover (mean 11.9 s, slowest / mean 3.0):
   - 35 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 34 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 34 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 32 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 31 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 29 s `clang/lib/CodeGen/CGDecl.cpp`
   - 29 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 29 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 29 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 28 s `clang/lib/Sema/SemaExprCXX.cpp`

7. plan 1 (mean 33.2 s, slowest / mean 2.9):
   - 96 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 91 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 88 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 88 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 87 s `clang/lib/Sema/SemaExpr.cpp`
   - 85 s `clang/lib/Sema/SemaTemplate.cpp`
   - 85 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 84 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 82 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 79 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`

8. plain map (mean 18.1 s, slowest / mean 3.2):
   - 57 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 54 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 53 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 50 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 48 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 48 s `clang/lib/Interpreter/Interpreter.cpp`
   - 45 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 44 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 44 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 44 s `clang/lib/CodeGen/CGBuiltin.cpp`

9. plan, placements: discover (mean 11.9 s, slowest / mean 3.0):
   - 36 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 34 s `clang/lib/Sema/SemaExpr.cpp`
   - 33 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 32 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 32 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 31 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 30 s `clang/lib/CodeGen/CGDecl.cpp`
   - 29 s `clang/lib/Sema/SemaTemplate.cpp`
   - 29 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`

10. plan, placements: check (mean 7.6 s, slowest / mean 2.8):
   - 21 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 20 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 20 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 20 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 19 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 19 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 18 s `clang/lib/Sema/SemaExpr.cpp`
   - 18 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 17 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 17 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`

11. plan 2 (mean 33.7 s, slowest / mean 2.9):
   - 97 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 96 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 93 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 87 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 86 s `clang/lib/Sema/SemaExpr.cpp`
   - 86 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 86 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 84 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 82 s `clang/lib/Sema/SemaTemplate.cpp`
   - 82 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`

12. judgment 1 (mean 30.0 s, slowest / mean 6.4):
   - 193 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 164 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 145 s `clang/unittests/CodeGen/BufferSourceTest.cpp`
   - 141 s `clang/unittests/StaticAnalyzer/SValTest.cpp`
   - 137 s `clang/tools/clang-repl/ClangRepl.cpp`
   - 137 s `clang/unittests/Tooling/RefactoringTest.cpp`
   - 132 s `clang/unittests/Tooling/RecursiveASTVisitorTests/TemplateArgumentLocTraverser.cpp`
   - 132 s `clang/unittests/Tooling/CommentHandlerTest.cpp`
   - 129 s `clang/unittests/Tooling/RecursiveASTVisitorTests/InitListExprPreOrder.cpp`
   - 127 s `clang/unittests/Tooling/RecursiveASTVisitorTests/LambdaDefaultCapture.cpp`
