| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 658 | 1242 | 40295 | 32.4 | 87 | 2.7 | 64 | 34 |
| 2 | survey, placements: discover | 11.9 | 171 | 1242 | 10482 | 8.4 | 24 | 2.9 | 64 | 960 |
| 3 | survey, placements: check | 14.8 | 166 | 1242 | 10180 | 8.2 | 23 | 2.8 | 64 | 1056 |
| 4 | survey, placements: rediscover | 17.5 | 27 | 176 | 1275 | 7.2 | 16 | 2.2 | 64 | 1064 |
| 5 | survey, with placements | 18.0 | 553 | 1242 | 33731 | 27.2 | 79 | 2.9 | 64 | 1069 |
| 6 | plan, placements: discover | 27.8 | 242 | 1242 | 14908 | 12.0 | 33 | 2.8 | 64 | 1302 |
| 7 | plan 1 | 31.8 | 670 | 1242 | 41102 | 33.1 | 92 | 2.8 | 64 | 1319 |
| 8 | plain map | 44.2 | 400 | 1242 | 22173 | 17.9 | 57 | 3.2 | 64 | 3913 |
| 9 | plan, placements: discover | 51.3 | 244 | 1242 | 15004 | 12.1 | 33 | 2.8 | 64 | 3652 |
| 10 | plan, placements: check | 55.4 | 150 | 1242 | 9225 | 7.4 | 21 | 2.8 | 64 | 3652 |
| 11 | plan 2 | 57.9 | 677 | 1242 | 41248 | 33.2 | 91 | 2.7 | 64 | 3652 |
| 12 | judgment 1 | 78.1 | 1562 | 1242 | 28155 | 22.7 | 86 | 3.8 | 36 | 9297 |
| 13 | judgment 2 | 106.7 | 3203 | 1242 | 28689 | 23.1 | 82 | 3.5 | 9 | 15714 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 72.0 | 45.4 | 1242 | 1242 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.3, 1.3 | {'completed': 1242} |
| 2 | survey, placements: discover | 64 | 64 | 72.0 | 16.8 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1242} |
| 3 | survey, placements: check | 64 | 64 | 72.0 | 16.9 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1242} |
| 4 | survey, placements: rediscover | 64 | 64 | 72.0 | 13.8 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 72.0 | 46.5 | 1242 | 1242 | 0 | 1 | 0.0 | 1.6, 1.5, 1.5, 1.4, 1.4 | {'completed': 1242} |
| 6 | plan, placements: discover | 64 | 64 | 72.0 | 26.3 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.9, 0.9, 0.8, 0.8 | {'completed': 1242} |
| 7 | plan 1 | 64 | 64 | 72.0 | 56.8 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.7, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 8 | plain map | 64 | 64 | 72.0 | 24.7 | 1242 | 1242 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.0 | {'completed': 1242} |
| 9 | plan, placements: discover | 64 | 64 | 72.0 | 28.5 | 1242 | 1242 | 0 | 1 | 0.0 | 0.9, 0.9, 0.8, 0.8, 0.8 | {'completed': 1242} |
| 10 | plan, placements: check | 64 | 64 | 72.0 | 15.2 | 1242 | 1242 | 0 | 1 | 0.0 | 0.5, 0.5, 0.4, 0.4, 0.4 | {'completed': 1242} |
| 11 | plan 2 | 64 | 64 | 72.0 | 55.0 | 1242 | 1242 | 0 | 1 | 0.0 | 1.8, 1.8, 1.7, 1.7, 1.7 | {'completed': 1242} |
| 12 | judgment 1 | 64 | 36 | 72.0 | 73.0 | 1242 | 1343 | 93 | 4 | 8.8 | 6.2, 6.2, 6.2, 6.2, 6.2 | {'killed_memory': 101, 'completed': 1242} |
| 13 | judgment 2 | 64 | 9 | 72.0 | 55.6 | 1242 | 1242 | 0 | 1 | 1.7 | 6.2, 6.2, 6.2, 6.2, 6.2 | {'completed': 1160, 'cancelled': 82} |

1. survey (mean 32.4 s, slowest / mean 2.7):
   - 87 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 84 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 83 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 83 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 82 s `clang/lib/Interpreter/Interpreter.cpp`
   - 81 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 80 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 78 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 74 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 74 s `clang/lib/CodeGen/BackendUtil.cpp`

2. survey, placements: discover (mean 8.4 s, slowest / mean 2.9):
   - 24 s `clang/lib/Sema/SemaExpr.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/Serialization/ASTReader.cpp`
   - 20 s `clang/lib/Sema/SemaTemplate.cpp`
   - 20 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`

3. survey, placements: check (mean 8.2 s, slowest / mean 2.8):
   - 23 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 20 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 19 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 19 s `clang/lib/Sema/SemaExpr.cpp`
   - 18 s `clang/lib/Sema/SemaOpenMP.cpp`

4. survey, placements: rediscover (mean 7.2 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 13 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 12 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 12 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/Parse/ParseCXXInlineMethods.cpp`
   - 12 s `clang/lib/Sema/SemaTemplateVariadic.cpp`

5. survey, with placements (mean 27.2 s, slowest / mean 2.9):
   - 79 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 77 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 75 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 73 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 70 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 68 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 68 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 67 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 66 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 66 s `clang/unittests/AST/ASTImporterTest.cpp`

6. plan, placements: discover (mean 12.0 s, slowest / mean 2.8):
   - 33 s `clang/lib/Sema/SemaExpr.cpp`
   - 32 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 32 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 31 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 30 s `clang/lib/Sema/SemaTemplate.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 29 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 29 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 29 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 29 s `clang/unittests/AST/ASTImporterTest.cpp`

7. plan 1 (mean 33.1 s, slowest / mean 2.8):
   - 92 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 88 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 88 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 85 s `clang/lib/Sema/SemaExpr.cpp`
   - 83 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 82 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 80 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 80 s `clang/lib/CodeGen/CGDecl.cpp`
   - 79 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 79 s `clang/lib/CodeGen/CodeGenAction.cpp`

8. plain map (mean 17.9 s, slowest / mean 3.2):
   - 57 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 55 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 49 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 48 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 47 s `clang/lib/Interpreter/Interpreter.cpp`
   - 47 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 47 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 45 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 43 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 42 s `clang/lib/CodeGen/BackendUtil.cpp`

9. plan, placements: discover (mean 12.1 s, slowest / mean 2.8):
   - 33 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 32 s `clang/lib/CodeGen/CGStmtOpenMP.cpp`
   - 31 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 31 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 31 s `clang/lib/CodeGen/CGExpr.cpp`
   - 31 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 30 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 30 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 30 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 30 s `clang/unittests/AST/ASTImporterTest.cpp`

10. plan, placements: check (mean 7.4 s, slowest / mean 2.8):
   - 21 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 20 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 19 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 19 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 18 s `clang/lib/Sema/SemaExpr.cpp`
   - 18 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 18 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 17 s `clang/lib/Interpreter/Interpreter.cpp`
   - 17 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`

11. plan 2 (mean 33.2 s, slowest / mean 2.7):
   - 91 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 88 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 85 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 85 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 83 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 82 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 82 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 82 s `clang/lib/Sema/SemaExpr.cpp`
   - 81 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 80 s `clang/lib/CodeGen/CodeGenPGO.cpp`

12. judgment 1 (mean 22.7 s, slowest / mean 3.8):
   - 86 s `clang/tools/clang-linker-wrapper/ClangLinkerWrapper.cpp`
   - 83 s `clang/tools/clang-nvlink-wrapper/ClangNVLinkWrapper.cpp`
   - 66 s `clang/tools/clang-fuzzer/handle-llvm/handle_llvm.cpp`
   - 61 s `clang/lib/Interpreter/IncrementalExecutor.cpp`
   - 56 s `clang/unittests/Format/TokenAnnotatorTest.cpp`
   - 53 s `clang/unittests/Format/MacroCallReconstructorTest.cpp`
   - 49 s `clang/lib/Format/Format.cpp`
   - 49 s `clang/lib/Format/MacroExpander.cpp`
   - 48 s `clang/unittests/Analysis/FlowSensitive/ArenaTest.cpp`
   - 47 s `clang/unittests/Format/ObjCPropertyAttributeOrderFixerTest.cpp`

13. judgment 2 (mean 23.1 s, slowest / mean 3.5):
   - 82 s `clang/tools/clang-linker-wrapper/ClangLinkerWrapper.cpp`
   - 79 s `clang/tools/clang-nvlink-wrapper/ClangNVLinkWrapper.cpp`
   - 59 s `clang/tools/clang-fuzzer/handle-llvm/handle_llvm.cpp`
   - 57 s `clang/lib/Basic/DiagnosticIDs.cpp`
   - 56 s `clang/lib/Interpreter/IncrementalExecutor.cpp`
   - 56 s `clang/lib/Basic/Targets.cpp`
   - 53 s `clang/unittests/Format/TokenAnnotatorTest.cpp`
   - 52 s `clang/unittests/Lex/LexerTest.cpp`
   - 52 s `clang/unittests/Lex/PPDependencyDirectivesTest.cpp`
   - 49 s `clang/lib/Driver/ToolChains/Darwin.cpp`
