| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 664 | 1224 | 40849 | 33.4 | 94 | 2.8 | 64 | 29 |
| 2 | survey, placements: discover | 11.6 | 175 | 1224 | 10776 | 8.8 | 24 | 2.7 | 64 | 843 |
| 3 | survey, placements: check | 14.6 | 170 | 1224 | 10415 | 8.5 | 23 | 2.7 | 64 | 938 |
| 4 | survey, placements: rediscover | 17.4 | 27 | 174 | 1295 | 7.4 | 16 | 2.2 | 64 | 946 |
| 5 | survey, with placements | 17.9 | 563 | 1224 | 34292 | 28.0 | 82 | 2.9 | 64 | 951 |
| 6 | plan, placements: discover | 27.8 | 283 | 1224 | 17139 | 14.0 | 43 | 3.0 | 64 | 1534 |
| 7 | plan, placements: check | 32.5 | 167 | 1224 | 10247 | 8.4 | 23 | 2.7 | 64 | 1705 |
| 8 | plan, placements: rediscover | 35.3 | 65 | 283 | 3359 | 11.9 | 33 | 2.8 | 64 | 1734 |
| 9 | plan 1 | 36.4 | 708 | 1224 | 42876 | 35.0 | 102 | 2.9 | 64 | 1735 |
| 10 | plain map | 56.1 | 436 | 1224 | 18568 | 15.2 | 56 | 3.7 | 53 | 3747 |
| 11 | plan, placements: discover | 64.8 | 281 | 1224 | 17020 | 13.9 | 42 | 3.0 | 64 | 3681 |
| 12 | plan, placements: check | 69.5 | 166 | 1224 | 10193 | 8.3 | 22 | 2.7 | 64 | 3681 |
| 13 | plan, placements: rediscover | 72.3 | 67 | 308 | 3556 | 11.5 | 34 | 2.9 | 64 | 3681 |
| 14 | plan 2 | 73.4 | 702 | 1224 | 42325 | 34.6 | 101 | 2.9 | 64 | 3681 |
| 15 | plan, placements: discover | 94.4 | 311 | 1224 | 13090 | 10.7 | 33 | 3.1 | 52 | 3879 |
| 16 | plan, placements: check | 99.6 | 165 | 1224 | 10139 | 8.3 | 22 | 2.7 | 64 | 3879 |
| 17 | plan, placements: rediscover | 102.3 | 66 | 308 | 3529 | 11.5 | 32 | 2.8 | 64 | 3879 |
| 18 | plan 3 | 103.5 | 703 | 1224 | 42371 | 34.6 | 99 | 2.9 | 64 | 3879 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 72.0 | 45.1 | 1224 | 1224 | 0 | 1 | 0.0 | 1.5, 1.4, 1.4, 1.4, 1.3 | {'completed': 1224} |
| 2 | survey, placements: discover | 64 | 64 | 72.0 | 17.9 | 1224 | 1224 | 0 | 1 | 0.0 | 0.9, 0.7, 0.7, 0.7, 0.6 | {'completed': 1224} |
| 3 | survey, placements: check | 64 | 64 | 72.0 | 16.4 | 1224 | 1224 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.4 | {'completed': 1224} |
| 4 | survey, placements: rediscover | 64 | 64 | 72.0 | 13.9 | 174 | 174 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 174} |
| 5 | survey, with placements | 64 | 64 | 72.0 | 47.4 | 1224 | 1224 | 0 | 1 | 0.0 | 1.5, 1.5, 1.5, 1.4, 1.4 | {'completed': 1224} |
| 6 | plan, placements: discover | 64 | 64 | 72.0 | 27.6 | 1224 | 1224 | 0 | 1 | 0.0 | 1.4, 1.4, 1.4, 1.4, 1.3 | {'completed': 1224} |
| 7 | plan, placements: check | 64 | 64 | 72.0 | 16.7 | 1224 | 1224 | 0 | 1 | 0.0 | 0.8, 0.6, 0.6, 0.6, 0.6 | {'completed': 1224} |
| 8 | plan, placements: rediscover | 64 | 64 | 72.0 | 23.1 | 283 | 283 | 0 | 1 | 0.0 | 1.1, 1.1, 1.1, 1.1, 1.1 | {'completed': 283} |
| 9 | plan 1 | 64 | 64 | 72.0 | 58.2 | 1224 | 1224 | 0 | 1 | 0.0 | 2.5, 2.3, 2.3, 2.3, 2.3 | {'completed': 1224} |
| 10 | plain map | 64 | 53 | 72.0 | 18.1 | 1224 | 1224 | 0 | 1 | 0.0 | 1.2, 1.1, 1.1, 1.1, 1.0 | {'completed': 1224} |
| 11 | plan, placements: discover | 64 | 64 | 72.0 | 29.2 | 1224 | 1224 | 0 | 1 | 0.0 | 1.4, 1.4, 1.4, 1.4, 1.3 | {'completed': 1224} |
| 12 | plan, placements: check | 64 | 64 | 72.0 | 16.5 | 1224 | 1224 | 0 | 1 | 0.0 | 0.8, 0.6, 0.6, 0.6, 0.6 | {'completed': 1224} |
| 13 | plan, placements: rediscover | 64 | 64 | 72.0 | 22.2 | 308 | 308 | 0 | 1 | 0.0 | 1.1, 1.1, 1.1, 1.1, 1.1 | {'completed': 308} |
| 14 | plan 2 | 64 | 64 | 72.0 | 58.3 | 1224 | 1224 | 0 | 1 | 0.0 | 2.5, 2.3, 2.3, 2.3, 2.3 | {'completed': 1224} |
| 15 | plan, placements: discover | 64 | 52 | 72.0 | 18.1 | 1224 | 1224 | 0 | 1 | 0.0 | 1.4, 1.4, 1.4, 1.4, 1.3 | {'completed': 1224} |
| 16 | plan, placements: check | 64 | 64 | 72.0 | 16.3 | 1224 | 1224 | 0 | 1 | 0.0 | 0.8, 0.6, 0.6, 0.6, 0.6 | {'completed': 1224} |
| 17 | plan, placements: rediscover | 64 | 64 | 72.0 | 22.3 | 308 | 308 | 0 | 1 | 0.0 | 1.1, 1.1, 1.1, 1.1, 1.1 | {'completed': 308} |
| 18 | plan 3 | 64 | 64 | 72.0 | 59.3 | 1224 | 1224 | 0 | 1 | 0.0 | 2.5, 2.3, 2.3, 2.3, 2.3 | {'completed': 1224} |

1. survey (mean 33.4 s, slowest / mean 2.8):
   - 94 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 88 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 88 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 86 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 86 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 84 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 84 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 80 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 78 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 77 s `clang/lib/Sema/SemaExpr.cpp`
   - 76 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 76 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 75 s `clang/lib/CodeGen/CGDecl.cpp`
   - 74 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 74 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 74 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 74 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 74 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 73 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 73 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`

2. survey, placements: discover (mean 8.8 s, slowest / mean 2.7):
   - 24 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 23 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 23 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 22 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 21 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 21 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 20 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 20 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 20 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 20 s `clang/lib/CodeGen/CGDecl.cpp`
   - 20 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 19 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 19 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 19 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 19 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 19 s `clang/unittests/Interpreter/InterpreterTest.cpp`

3. survey, placements: check (mean 8.5 s, slowest / mean 2.7):
   - 23 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 23 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 19 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 18 s `clang/lib/CodeGen/CodeGenFunction.cpp`
   - 18 s `clang/lib/Sema/SemaDeclAttr.cpp`
   - 18 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 18 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 18 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 18 s `clang/lib/CodeGen/CGException.cpp`
   - 18 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 18 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 18 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 18 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`

4. survey, placements: rediscover (mean 7.4 s, slowest / mean 2.2):
   - 16 s `clang/lib/Sema/SemaConcept.cpp`
   - 15 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 14 s `clang/lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp`
   - 13 s `clang/lib/Serialization/ASTReaderStmt.cpp`
   - 13 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 13 s `clang/lib/Serialization/ASTWriterStmt.cpp`
   - 12 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 12 s `clang/lib/Parse/ParseCXXInlineMethods.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`
   - 12 s `clang/lib/Sema/SemaPseudoObject.cpp`
   - 12 s `clang/lib/StaticAnalyzer/Checkers/StdLibraryFunctionsChecker.cpp`
   - 11 s `clang/unittests/AST/RecursiveASTVisitorTest.cpp`
   - 11 s `clang/lib/StaticAnalyzer/Core/ExprEngine.cpp`
   - 11 s `clang/lib/StaticAnalyzer/Checkers/ArrayBoundCheckerV2.cpp`
   - 11 s `clang/lib/StaticAnalyzer/Checkers/GenericTaintChecker.cpp`
   - 11 s `clang/lib/StaticAnalyzer/Core/BugSuppression.cpp`
   - 11 s `clang/lib/ARCMigrate/TransAutoreleasePool.cpp`
   - 11 s `clang/lib/StaticAnalyzer/Checkers/IteratorModeling.cpp`

5. survey, with placements (mean 28.0 s, slowest / mean 2.9):
   - 82 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 77 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 76 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 74 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 71 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 71 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 70 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 68 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 68 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 67 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 67 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 66 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 66 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 66 s `clang/lib/Sema/SemaExpr.cpp`
   - 66 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 65 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 64 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 63 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 63 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 62 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`

6. plan, placements: discover (mean 14.0 s, slowest / mean 3.0):
   - 43 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 41 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 41 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 40 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 39 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 38 s `clang/lib/Sema/SemaExpr.cpp`
   - 37 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 37 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 36 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 36 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 34 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 34 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 34 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 34 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 34 s `clang/unittests/Serialization/ForceCheckFileInputTest.cpp`
   - 33 s `clang/unittests/ASTMatchers/ASTMatchersNodeTest.cpp`
   - 33 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 33 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 33 s `clang/unittests/Rename/RenameMemberTest.cpp`
   - 33 s `clang/unittests/Analysis/FlowSensitive/DeterminismTest.cpp`

7. plan, placements: check (mean 8.4 s, slowest / mean 2.7):
   - 23 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 21 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 20 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 19 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 19 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 18 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 18 s `clang/lib/CodeGen/CGDecl.cpp`
   - 18 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 18 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 18 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 18 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 18 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 18 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 18 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 18 s `clang/lib/Sema/SemaOpenMP.cpp`

8. plan, placements: rediscover (mean 11.9 s, slowest / mean 2.8):
   - 33 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 30 s `clang/unittests/Analysis/FlowSensitive/RecordOpsTest.cpp`
   - 29 s `clang/lib/Analysis/UnsafeBufferUsage.cpp`
   - 29 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 28 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 27 s `clang/unittests/AST/Interp/Descriptor.cpp`
   - 26 s `clang/lib/Sema/SemaConcept.cpp`
   - 26 s `clang/unittests/AST/Interp/toAPValue.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`
   - 26 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 25 s `clang/lib/StaticAnalyzer/Checkers/WebKit/UncountedLocalVarsChecker.cpp`
   - 24 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 23 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 23 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 23 s `clang/lib/Sema/AnalysisBasedWarnings.cpp`
   - 23 s `clang/unittests/Analysis/FlowSensitive/ASTOpsTest.cpp`
   - 23 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/DebugSupportTest.cpp`
   - 22 s `clang/lib/ASTMatchers/GtestMatchers.cpp`
   - 22 s `clang/unittests/Tooling/ExecutionTest.cpp`

9. plan 1 (mean 35.0 s, slowest / mean 2.9):
   - 102 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 99 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 98 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 97 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 94 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 92 s `clang/lib/Sema/SemaExpr.cpp`
   - 91 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 90 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 90 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 89 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 86 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 85 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 84 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 84 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 84 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 84 s `clang/unittests/Analysis/FlowSensitive/DebugSupportTest.cpp`
   - 83 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 83 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
   - 82 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 82 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`

10. plain map (mean 15.2 s, slowest / mean 3.7):
   - 56 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 45 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 44 s `clang/lib/Sema/SemaExpr.cpp`
   - 41 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 40 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 39 s `clang/lib/CodeGen/CGStmtOpenMP.cpp`
   - 39 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 39 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 38 s `clang/lib/Sema/SemaTemplate.cpp`
   - 37 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 37 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 37 s `clang/lib/Serialization/ASTReader.cpp`
   - 37 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 37 s `clang/unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp`
   - 37 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 36 s `clang/lib/Sema/SemaConcept.cpp`
   - 36 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 35 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 35 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 34 s `clang/lib/CodeGen/CoverageMappingGen.cpp`

11. plan, placements: discover (mean 13.9 s, slowest / mean 3.0):
   - 42 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 41 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 40 s `clang/lib/Sema/SemaExpr.cpp`
   - 40 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 39 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 38 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 37 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 37 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 36 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 36 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 35 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 34 s `clang/unittests/Serialization/ForceCheckFileInputTest.cpp`
   - 34 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 34 s `clang/unittests/ASTMatchers/ASTMatchersNodeTest.cpp`
   - 34 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 34 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 34 s `clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp`
   - 33 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 33 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 33 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`

12. plan, placements: check (mean 8.3 s, slowest / mean 2.7):
   - 22 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 22 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 21 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 19 s `clang/lib/CodeGen/CGDecl.cpp`
   - 19 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 18 s `clang/lib/Frontend/CompilerInvocation.cpp`
   - 18 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 18 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 18 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 18 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 18 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 18 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 18 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 18 s `clang/lib/CodeGen/CoverageMappingGen.cpp`
   - 18 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`

13. plan, placements: rediscover (mean 11.5 s, slowest / mean 2.9):
   - 34 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 31 s `clang/lib/Analysis/UnsafeBufferUsage.cpp`
   - 31 s `clang/unittests/Analysis/FlowSensitive/RecordOpsTest.cpp`
   - 28 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 27 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`
   - 26 s `clang/unittests/AST/Interp/Descriptor.cpp`
   - 26 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 26 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 25 s `clang/unittests/AST/Interp/toAPValue.cpp`
   - 25 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 25 s `clang/lib/Sema/SemaConcept.cpp`
   - 25 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 24 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`
   - 24 s `clang/lib/Sema/AnalysisBasedWarnings.cpp`
   - 24 s `clang/lib/StaticAnalyzer/Checkers/WebKit/UncountedLocalVarsChecker.cpp`
   - 23 s `clang/unittests/Tooling/ExecutionTest.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/DebugSupportTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/ASTOpsTest.cpp`
   - 21 s `clang/lib/StaticAnalyzer/Core/BugSuppression.cpp`

14. plan 2 (mean 34.6 s, slowest / mean 2.9):
   - 101 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 98 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 92 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 92 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 91 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 91 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 91 s `clang/lib/Sema/SemaExpr.cpp`
   - 91 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 89 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 87 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 86 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 85 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 83 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 82 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 82 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 81 s `clang/unittests/Analysis/FlowSensitive/DeterminismTest.cpp`
   - 81 s `clang/unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp`
   - 81 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 80 s `clang/lib/CodeGen/ObjectFilePCHContainerOperations.cpp`
   - 80 s `clang/unittests/Analysis/FlowSensitive/TestingSupport.cpp`

15. plan, placements: discover (mean 10.7 s, slowest / mean 3.1):
   - 33 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 32 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 32 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 31 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 31 s `clang/unittests/Tooling/TransformerTest.cpp`
   - 30 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 30 s `clang/lib/Sema/SemaExpr.cpp`
   - 29 s `clang/unittests/Serialization/ForceCheckFileInputTest.cpp`
   - 29 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 28 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 28 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 28 s `clang/unittests/Analysis/FlowSensitive/TransferBranchTest.cpp`
   - 27 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 27 s `clang/unittests/Analysis/FlowSensitive/DeterminismTest.cpp`
   - 27 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 26 s `clang/unittests/AST/ASTImporterODRStrategiesTest.cpp`
   - 26 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/MultiVarConstantPropagationTest.cpp`
   - 26 s `clang/lib/ExtractAPI/ExtractAPIConsumer.cpp`

16. plan, placements: check (mean 8.3 s, slowest / mean 2.7):
   - 22 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 22 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 21 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 21 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 21 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 19 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 19 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 19 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 19 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 18 s `clang/lib/CodeGen/CGOpenMPRuntime.cpp`
   - 18 s `clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`
   - 18 s `clang/lib/CodeGen/BackendUtil.cpp`
   - 18 s `clang/unittests/Interpreter/InterpreterTest.cpp`
   - 18 s `clang/lib/CodeGen/CGDecl.cpp`
   - 18 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 18 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 18 s `clang/unittests/Interpreter/InterpreterExtensionsTest.cpp`
   - 18 s `clang/lib/CodeGen/CodeGenPGO.cpp`

17. plan, placements: rediscover (mean 11.5 s, slowest / mean 2.8):
   - 32 s `clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp`
   - 30 s `clang/unittests/Analysis/FlowSensitive/RecordOpsTest.cpp`
   - 29 s `clang/lib/Analysis/UnsafeBufferUsage.cpp`
   - 28 s `clang/lib/StaticAnalyzer/Checkers/StreamChecker.cpp`
   - 28 s `clang/lib/StaticAnalyzer/Core/BugReporterVisitors.cpp`
   - 26 s `clang/unittests/AST/Interp/Descriptor.cpp`
   - 26 s `clang/lib/Sema/SemaConcept.cpp`
   - 26 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 26 s `clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp`
   - 26 s `clang/unittests/AST/Interp/toAPValue.cpp`
   - 25 s `clang/lib/StaticAnalyzer/Checkers/WebKit/UncountedLocalVarsChecker.cpp`
   - 24 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 23 s `clang/lib/Analysis/FlowSensitive/Transfer.cpp`
   - 23 s `clang/lib/StaticAnalyzer/Core/BugReporter.cpp`
   - 23 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/ASTOpsTest.cpp`
   - 22 s `clang/lib/ASTMatchers/GtestMatchers.cpp`
   - 22 s `clang/unittests/Analysis/FlowSensitive/DebugSupportTest.cpp`
   - 22 s `clang/lib/Sema/AnalysisBasedWarnings.cpp`
   - 21 s `clang/lib/StaticAnalyzer/Checkers/ErrnoModeling.cpp`

18. plan 3 (mean 34.6 s, slowest / mean 2.9):
   - 99 s `clang/unittests/Analysis/FlowSensitive/TransferTest.cpp`
   - 97 s `clang/unittests/Tooling/SourceCodeTest.cpp`
   - 97 s `clang/lib/ASTMatchers/Dynamic/Registry.cpp`
   - 95 s `clang/lib/CodeGen/CodeGenModule.cpp`
   - 92 s `clang/unittests/Interpreter/IncrementalProcessingTest.cpp`
   - 91 s `clang/lib/Sema/SemaExpr.cpp`
   - 89 s `clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp`
   - 88 s `clang/lib/CodeGen/CodeGenAction.cpp`
   - 88 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 88 s `clang/unittests/Interpreter/CodeCompletionTest.cpp`
   - 83 s `clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp`
   - 82 s `clang/lib/CodeGen/CodeGenPGO.cpp`
   - 82 s `clang/unittests/Analysis/FlowSensitive/DebugSupportTest.cpp`
   - 82 s `clang/lib/CodeGen/CGDebugInfo.cpp`
   - 81 s `clang/unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp`
   - 81 s `clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp`
   - 81 s `clang/unittests/ASTMatchers/ASTMatchersTraversalTest.cpp`
   - 80 s `clang/lib/CodeGen/CGBuiltin.cpp`
   - 80 s `clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp`
   - 80 s `clang/unittests/Analysis/FlowSensitive/SingleVarConstantPropagationTest.cpp`
