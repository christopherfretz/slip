| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 639 | 1242 | 39165 | 31.5 | 85 | 2.7 | 64 | 33 |
| 2 | survey, placements: discover | 11.6 | 170 | 1242 | 10464 | 8.4 | 23 | 2.7 | 64 | 958 |
| 3 | survey, placements: check | 14.5 | 165 | 1242 | 10166 | 8.2 | 22 | 2.7 | 64 | 1053 |
| 4 | survey, placements: rediscover | 17.2 | 27 | 176 | 1256 | 7.1 | 16 | 2.2 | 64 | 1061 |
| 5 | survey, with placements | 17.7 | 543 | 1242 | 33196 | 26.7 | 78 | 2.9 | 64 | 1066 |
| 6 | plan, placements: discover | 27.2 | 230 | 1242 | 14118 | 11.4 | 32 | 2.8 | 64 | 1315 |
| 7 | plan 1 | 31.1 | 646 | 1242 | 39248 | 31.6 | 86 | 2.7 | 64 | 1328 |
| 8 | plain map | 43.0 | 384 | 1242 | 23637 | 19.0 | 59 | 3.1 | 64 | 3929 |
| 9 | judgment 1 | 50.0 | 2600 | 1242 | 109968 | 88.5 | 347 | 3.9 | 50 | 7114 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 88.0 | 44.9 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.4, 1.4 | {'completed': 1242} |
| 2 | survey, placements: discover | 64 | 64 | 88.0 | 18.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1242} |
| 3 | survey, placements: check | 64 | 64 | 88.0 | 16.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1242} |
| 4 | survey, placements: rediscover | 64 | 64 | 88.0 | 13.7 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 88.0 | 46.0 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.5, 1.5, 1.5, 1.4 | {'completed': 1242} |
| 6 | plan, placements: discover | 64 | 64 | 88.0 | 24.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.8, 0.8, 0.8, 0.8 | {'completed': 1242} |
| 7 | plan 1 | 64 | 64 | 88.0 | 53.8 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 8 | plain map | 64 | 64 | 88.0 | 32.5 | 1242 | 1242 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.1 | {'completed': 1242} |
| 9 | judgment 1 | 64 | 50 | 88.0 | 54.6 | 1242 | 1242 | 0 | 1 | 0.0 | 3.3, 3.2, 3.2, 3.2, 3.1 | {'completed': 1242} |

1. survey (mean 31.5 s, slowest / mean 2.7):
   - 85 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 85 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 84 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 81 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 79 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 75 s `clang/lib/Interpreter/Interpreter.cpp`
   - 74 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 73 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 72 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 72 s `clang/lib/CodeGen/BackendUtil.cpp`

2. survey, placements: discover (mean 8.4 s, slowest / mean 2.7):
   - 23 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 22 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 20 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 19 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`

3. survey, placements: check (mean 8.2 s, slowest / mean 2.7):
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 19 s `clang/lib/Sema/SemaDeclAttr.cpp`
   - 18 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 18 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`

4. survey, placements: rediscover (mean 7.1 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 14 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 12 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 12 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 12 s `clang/lib/Parse/ParseCXXInlineMethods.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`
   - 11 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`

5. survey, with placements (mean 26.7 s, slowest / mean 2.9):
   - 78 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 76 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 72 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 68 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 68 s `clang/lib/Sema/SemaExpr.cpp`
   - 68 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 66 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 66 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 66 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 65 s `clang/lib/CodeGen/CGDebugInfo.cpp`

6. plan, placements: discover (mean 11.4 s, slowest / mean 2.8):
   - 32 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 31 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 30 s `clang/lib/Sema/SemaExpr.cpp`
   - 29 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 29 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 29 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 28 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 28 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 27 s `clang/lib/Sema/SemaTemplate.cpp`

7. plan 1 (mean 31.6 s, slowest / mean 2.7):
   - 86 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 85 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 84 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 82 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 82 s `clang/lib/Sema/SemaExpr.cpp`
   - 80 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 77 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 77 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 76 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 76 s `clang/lib/Interpreter/Interpreter.cpp`

8. plain map (mean 19.0 s, slowest / mean 3.1):
   - 59 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 58 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 52 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 52 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 50 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 48 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 48 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 48 s `clang/lib/Sema/SemaExpr.cpp`
   - 48 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 47 s `clang/lib/CodeGen/CGDebugInfo.cpp`

9. judgment 1 (mean 88.5 s, slowest / mean 3.9):
   - 347 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 278 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 265 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 256 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 256 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 251 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 244 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 241 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 241 s `clang/lib/Sema/SemaExpr.cpp`
   - 240 s `clang/lib/Sema/SemaExprCXX.cpp`
