| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 663 | 1236 | 40770 | 33.0 | 92 | 2.8 | 64 | 33 |
| 2 | survey, placements: discover | 11.6 | 176 | 1236 | 10782 | 8.7 | 23 | 2.7 | 64 | 853 |
| 3 | survey, placements: check | 14.5 | 172 | 1236 | 10517 | 8.5 | 23 | 2.7 | 64 | 949 |
| 4 | survey, placements: rediscover | 17.4 | 28 | 176 | 1314 | 7.5 | 16 | 2.2 | 64 | 957 |
| 5 | survey, with placements | 17.9 | 567 | 1236 | 34682 | 28.1 | 81 | 2.9 | 64 | 962 |
| 6 | plan, placements: discover | 27.9 | 260 | 1236 | 15870 | 12.8 | 33 | 2.5 | 64 | 1603 |
| 7 | plan, placements: check | 32.2 | 170 | 1236 | 10446 | 8.5 | 23 | 2.7 | 64 | 1789 |
| 8 | plan, placements: rediscover | 35.0 | 57 | 286 | 3162 | 11.1 | 28 | 2.6 | 64 | 1818 |
| 9 | plan 1 | 36.0 | 703 | 1236 | 42704 | 34.5 | 96 | 2.8 | 64 | 1818 |
| 10 | plain map | 55.4 | 437 | 1236 | 19290 | 15.6 | 50 | 3.2 | 53 | 3295 |
| 11 | plan, placements: discover | 64.0 | 270 | 1236 | 16534 | 13.4 | 36 | 2.7 | 64 | 3252 |
| 12 | plan, placements: check | 68.5 | 166 | 1236 | 10195 | 8.2 | 21 | 2.5 | 64 | 3252 |
| 13 | plan, placements: rediscover | 71.2 | 62 | 290 | 3342 | 11.5 | 27 | 2.4 | 64 | 3252 |
| 14 | plan 2 | 72.3 | 704 | 1236 | 42679 | 34.5 | 96 | 2.8 | 64 | 3252 |
| 15 | judgment 1 | 100.5 | 1378 | 1236 | 22978 | 18.6 | 87 | 4.7 | 45 | 6372 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 72.0 | 45.1 | 1236 | 1236 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.4, 1.3 | {'completed': 1236} |
| 2 | survey, placements: discover | 64 | 64 | 72.0 | 17.5 | 1236 | 1236 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1236} |
| 3 | survey, placements: check | 64 | 64 | 72.0 | 16.5 | 1236 | 1236 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1236} |
| 4 | survey, placements: rediscover | 64 | 64 | 72.0 | 13.8 | 176 | 176 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 176} |
| 5 | survey, with placements | 64 | 64 | 72.0 | 48.2 | 1236 | 1236 | 0 | 1 | 0.0 | 1.5, 1.5, 1.5, 1.4, 1.4 | {'completed': 1236} |
| 6 | plan, placements: discover | 64 | 64 | 72.0 | 27.1 | 1236 | 1236 | 0 | 1 | 0.0 | 1.0, 1.0, 0.9, 0.9, 0.9 | {'completed': 1236} |
| 7 | plan, placements: check | 64 | 64 | 72.0 | 16.9 | 1236 | 1236 | 0 | 1 | 0.0 | 0.8, 0.6, 0.6, 0.6, 0.6 | {'completed': 1236} |
| 8 | plan, placements: rediscover | 64 | 64 | 72.0 | 21.2 | 286 | 286 | 0 | 1 | 0.0 | 0.8, 0.8, 0.8, 0.8, 0.8 | {'completed': 286} |
| 9 | plan 1 | 64 | 64 | 72.0 | 58.2 | 1236 | 1236 | 0 | 1 | 0.0 | 2.5, 2.3, 2.3, 2.3, 2.2 | {'completed': 1236} |
| 10 | plain map | 64 | 53 | 72.0 | 20.8 | 1236 | 1236 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.0 | {'completed': 1236} |
| 11 | plan, placements: discover | 64 | 64 | 72.0 | 29.3 | 1236 | 1236 | 0 | 1 | 0.0 | 1.0, 1.0, 1.0, 0.9, 0.9 | {'completed': 1236} |
| 12 | plan, placements: check | 64 | 64 | 72.0 | 16.1 | 1236 | 1236 | 0 | 1 | 0.0 | 0.8, 0.6, 0.6, 0.6, 0.6 | {'completed': 1236} |
| 13 | plan, placements: rediscover | 64 | 64 | 72.0 | 22.5 | 290 | 290 | 0 | 1 | 0.0 | 0.8, 0.8, 0.8, 0.8, 0.8 | {'completed': 290} |
| 14 | plan 2 | 64 | 64 | 72.0 | 56.8 | 1236 | 1236 | 0 | 1 | 0.0 | 2.5, 2.3, 2.3, 2.3, 2.2 | {'completed': 1236} |
| 15 | judgment 1 | 64 | 45 | 72.0 | 72.9 | 1236 | 1256 | 20 | 2 | 1.7 | 4.6, 4.6, 4.6, 4.6, 4.6 | {'completed': 1236, 'killed_memory': 20} |

1. survey (mean 33.0 s, slowest / mean 2.8):
   - 92 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 86 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 84 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 82 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 80 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 79 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 79 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 77 s `clang/lib/Interpreter/Interpreter.cpp`
   - 77 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 76 s `clang/lib/Frontend/CompilerInvocation.cpp`

2. survey, placements: discover (mean 8.7 s, slowest / mean 2.7):
   - 23 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 23 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 23 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 21 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 21 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`

3. survey, placements: check (mean 8.5 s, slowest / mean 2.7):
   - 23 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 23 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 20 s `clang/lib/Sema/SemaDeclAttr.cpp`
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 19 s `clang/lib/CodeGen/CodeGenPGO.cpp`

4. survey, placements: rediscover (mean 7.5 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 14 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 13 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 13 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 13 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 13 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 13 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`

5. survey, with placements (mean 28.1 s, slowest / mean 2.9):
   - 81 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 78 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 76 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 75 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 73 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 70 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 70 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 70 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 68 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 67 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`

6. plan, placements: discover (mean 12.8 s, slowest / mean 2.5):
   - 33 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 32 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 32 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 32 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 31 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 31 s `clang/lib/Sema/SemaExpr.cpp`
   - 31 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 30 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 30 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 29 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`

7. plan, placements: check (mean 8.5 s, slowest / mean 2.7):
   - 23 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 20 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 19 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 19 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`

8. plan, placements: rediscover (mean 11.1 s, slowest / mean 2.6):
   - 28 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 25 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 25 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 25 s `clang/lib/Sema/SemaConcept.cpp`
   - 24 s `clang/lib/Analysis/UnsafeBufferUsage.cpp`
   - 23 s `clang/lib/Sema/AnalysisBasedWarnings.cpp`
   - 23 s `clang/unittests/Analysis/FlowSensitive/RecordOpsTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`
   - 21 s `clang/unittests/Tooling/ExecutionTest.cpp`
   - 21 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`

9. plan 1 (mean 34.5 s, slowest / mean 2.8):
   - 96 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 95 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 90 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 90 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 90 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 88 s `clang/lib/Interpreter/Interpreter.cpp`
   - 87 s `clang/lib/Sema/SemaExpr.cpp`
   - 85 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 84 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 83 s `clang/lib/CodeGen/CGDebugInfo.cpp`

10. plain map (mean 15.6 s, slowest / mean 3.2):
   - 50 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 48 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 43 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 41 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 41 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 40 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 38 s `clang/tools/clang-repl/ClangRepl.cpp`
   - 38 s `clang/lib/Interpreter/Interpreter.cpp`
   - 37 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 37 s `clang/lib/CodeGen/CodeGenModule.cpp`

11. plan, placements: discover (mean 13.4 s, slowest / mean 2.7):
   - 36 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 34 s `clang/lib/Sema/SemaExpr.cpp`
   - 34 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 33 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 32 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 32 s `clang/lib/CodeGen/CGDecl.cpp`
   - 32 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 31 s `clang/lib/Interpreter/Interpreter.cpp`
   - 31 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 31 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`

12. plan, placements: check (mean 8.2 s, slowest / mean 2.5):
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 20 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 20 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 20 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 20 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 19 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 19 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 19 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 19 s `clang/lib/Interpreter/Interpreter.cpp`

13. plan, placements: rediscover (mean 11.5 s, slowest / mean 2.4):
   - 27 s `clang/lib/Sema/AnalysisBasedWarnings.cpp`
   - 27 s `clang/lib/Sema/SemaConcept.cpp`
   - 26 s `clang/lib/Analysis/UnsafeBufferUsage.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 25 s `clang/unittests/Analysis/FlowSensitive/RecordOpsTest.cpp`
   - 25 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 24 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 23 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 23 s `clang/unittests/AST/Interp/Descriptor.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`

14. plan 2 (mean 34.5 s, slowest / mean 2.8):
   - 96 s `clang/lib/Interpreter/Interpreter.cpp`
   - 92 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 91 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 91 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 89 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 86 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 84 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 84 s `clang/lib/Sema/SemaExpr.cpp`
   - 84 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 83 s `clang/unittests/Interpreter/InterpreterTest.cpp`

15. judgment 1 (mean 18.6 s, slowest / mean 4.7):
   - 87 s `clang/tools/clang-linker-wrapper/ClangLinkerWrapper.cpp`
   - 81 s `clang/tools/clang-nvlink-wrapper/ClangNVLinkWrapper.cpp`
   - 65 s `clang/tools/clang-fuzzer/handle-llvm/handle_llvm.cpp`
   - 39 s `clang/tools/driver/cc1gen_reproducer_main.cpp`
   - 38 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 37 s `clang/tools/libclang/CIndexer.cpp`
   - 37 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 37 s `clang/lib/Tooling/InterpolatingCompilationDatabase.cpp`
   - 36 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 36 s `clang/lib/CodeGen/CodeGenModule.cpp`
