| # | Step | From minute | Wall, s | Units | CPU, s | CPU s a unit | Slowest unit, s | Slowest / mean | Workers at once | Top process at its end, MiB |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 0.0 | 153 | 308 | 8440 | 27.4 | 79 | 2.9 | 64 | 21 |
| 2 | survey, placements: discover | 2.7 | 41 | 308 | 2297 | 7.5 | 22 | 2.9 | 64 | 237 |
| 3 | survey, placements: check | 3.4 | 38 | 308 | 2178 | 7.1 | 21 | 3.0 | 64 | 251 |
| 4 | survey, placements: rediscover | 4.1 | 11 | 68 | 317 | 4.7 | 11 | 2.3 | 64 | 254 |
| 5 | survey, with placements | 4.2 | 126 | 308 | 7075 | 23.0 | 72 | 3.1 | 64 | 288 |
| 6 | plan, placements: discover | 6.5 | 61 | 308 | 3473 | 11.3 | 33 | 3.0 | 64 | 428 |
| 7 | plan, placements: check | 7.5 | 38 | 308 | 2176 | 7.1 | 21 | 2.9 | 64 | 428 |
| 8 | plan, placements: rediscover | 8.1 | 18 | 48 | 333 | 6.9 | 17 | 2.5 | 48 | 428 |
| 9 | plan 1 | 8.4 | 150 | 308 | 8395 | 27.3 | 85 | 3.1 | 64 | 443 |
| 10 | plain map | 12.1 | 92 | 308 | 4776 | 15.5 | 53 | 3.4 | 64 | 1470 |
| 11 | judgment 1 | 15.1 | 92 | 308 | 4954 | 16.1 | 55 | 3.4 | 64 | 3835 |
| 12 | judgment 2 | 18.1 | 100 | 308 | 4266 | 13.9 | 49 | 3.6 | 49 | 7407 |

| # | Step | Cores | Workers at once | Budget, GiB | Peak sum, GiB | Units | Starts | Started again | Most starts | Worker minutes not completed | Five largest, GiB | Ends |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | survey | 64 | 64 | 80.0 | 38.7 | 308 | 308 | 0 | 1 | 0.0 | 1.3, 1.2, 1.2, 1.2, 1.1 | {'completed': 308} |
| 2 | survey, placements: discover | 64 | 64 | 80.0 | 15.0 | 308 | 308 | 0 | 1 | 0.0 | 0.6, 0.6, 0.6, 0.5, 0.5 | {'completed': 308} |
| 3 | survey, placements: check | 64 | 64 | 80.0 | 13.0 | 308 | 308 | 0 | 1 | 0.0 | 0.4, 0.4, 0.4, 0.4, 0.4 | {'completed': 308} |
| 4 | survey, placements: rediscover | 64 | 64 | 80.0 | 8.0 | 68 | 68 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.4, 0.4 | {'completed': 68} |
| 5 | survey, with placements | 64 | 64 | 80.0 | 38.2 | 308 | 308 | 0 | 1 | 0.0 | 1.3, 1.2, 1.2, 1.2, 1.2 | {'completed': 308} |
| 6 | plan, placements: discover | 64 | 64 | 80.0 | 23.2 | 308 | 308 | 0 | 1 | 0.0 | 0.9, 0.8, 0.8, 0.8, 0.8 | {'completed': 308} |
| 7 | plan, placements: check | 64 | 64 | 80.0 | 13.5 | 308 | 308 | 0 | 1 | 0.0 | 0.5, 0.5, 0.5, 0.5, 0.5 | {'completed': 308} |
| 8 | plan, placements: rediscover | 64 | 48 | 80.0 | 8.3 | 48 | 48 | 0 | 1 | 0.0 | 0.8, 0.7, 0.7, 0.6, 0.6 | {'completed': 48} |
| 9 | plan 1 | 64 | 64 | 80.0 | 45.2 | 308 | 308 | 0 | 1 | 0.0 | 1.9, 1.8, 1.8, 1.7, 1.7 | {'completed': 308} |
| 10 | plain map | 64 | 64 | 80.0 | 22.2 | 308 | 308 | 0 | 1 | 0.0 | 1.5, 0.9, 0.9, 0.9, 0.9 | {'completed': 308} |
| 11 | judgment 1 | 64 | 64 | 80.0 | 64.9 | 308 | 308 | 0 | 1 | 0.0 | 1.6, 1.3, 1.3, 1.3, 1.3 | {'completed': 308} |
| 12 | judgment 2 | 64 | 49 | 80.0 | 47.4 | 308 | 308 | 0 | 1 | 0.0 | 1.5, 1.3, 1.3, 1.3, 1.3 | {'completed': 308} |

1. survey (mean 27.4 s, slowest / mean 2.9):
   - 79 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 77 s `clang/lib/Sema/SemaExpr.cpp`
   - 73 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 72 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 71 s `clang/lib/Sema/SemaTemplate.cpp`
   - 67 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 66 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 66 s `clang/lib/Sema/SemaDecl.cpp`
   - 65 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 65 s `clang/lib/Sema/SemaTemplateDeduction.cpp`

2. survey, placements: discover (mean 7.5 s, slowest / mean 2.9):
   - 22 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 19 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 19 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 18 s `clang/lib/Sema/SemaTemplate.cpp`
   - 18 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 18 s `clang/lib/Sema/SemaDeclAttr.cpp`
   - 18 s `clang/lib/Basic/DiagnosticIDs.cpp`
   - 17 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 17 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`

3. survey, placements: check (mean 7.1 s, slowest / mean 3.0):
   - 21 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 20 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/lib/Sema/SemaDecl.cpp`
   - 19 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 18 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 17 s `clang/lib/Basic/DiagnosticIDs.cpp`
   - 17 s `clang/lib/Sema/SemaDeclAttr.cpp`
   - 17 s `clang/lib/Sema/SemaTemplate.cpp`
   - 17 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 16 s `clang/lib/Sema/SemaOpenMP.cpp`

4. survey, placements: rediscover (mean 4.7 s, slowest / mean 2.3):
   - 11 s `clang/lib/Sema/SemaConcept.cpp`
   - 10 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 9 s `clang/unittests/AST/RecursiveASTVisitorTest.cpp`
   - 9 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 8 s `clang/lib/Sema/SemaPseudoObject.cpp`
   - 8 s `clang/lib/Sema/SemaOpenACC.cpp`
   - 8 s `clang/lib/Sema/SemaHexagon.cpp`
   - 7 s `clang/lib/AST/ASTImporter.cpp`
   - 7 s `clang/lib/Sema/HLSLExternalSemaSource.cpp`
   - 7 s `clang/lib/Sema/MultiplexExternalSemaSource.cpp`

5. survey, with placements (mean 23.0 s, slowest / mean 3.1):
   - 72 s `clang/lib/Sema/SemaExpr.cpp`
   - 68 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 63 s `clang/lib/Sema/SemaTemplate.cpp`
   - 62 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 62 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 62 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 61 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 60 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 60 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 59 s `clang/lib/Sema/SemaDeclAttr.cpp`

6. plan, placements: discover (mean 11.3 s, slowest / mean 3.0):
   - 33 s `clang/lib/Sema/SemaExpr.cpp`
   - 32 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 30 s `clang/lib/Sema/SemaTemplate.cpp`
   - 30 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 29 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 28 s `clang/lib/Sema/SemaConcept.cpp`
   - 28 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 28 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 28 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 26 s `clang/lib/Sema/SemaDeclAttr.cpp`

7. plan, placements: check (mean 7.1 s, slowest / mean 2.9):
   - 21 s `clang/lib/Sema/SemaExpr.cpp`
   - 20 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 19 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 18 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 17 s `clang/lib/Basic/DiagnosticIDs.cpp`
   - 17 s `clang/lib/Sema/SemaTemplate.cpp`
   - 17 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 16 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 16 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 16 s `clang/lib/Sema/SemaDecl.cpp`

8. plan, placements: rediscover (mean 6.9 s, slowest / mean 2.5):
   - 17 s `clang/lib/Sema/SemaConcept.cpp`
   - 14 s `clang/lib/Sema/SemaCodeComplete.cpp`
   - 13 s `clang/lib/Sema/SemaTemplateVariadic.cpp`
   - 12 s `clang/unittests/AST/RecursiveASTVisitorTest.cpp`
   - 12 s `clang/lib/Sema/SemaPseudoObject.cpp`
   - 11 s `clang/lib/Sema/SemaSystemZ.cpp`
   - 10 s `clang/lib/Sema/CheckExprLifetime.cpp`
   - 10 s `clang/lib/Sema/HLSLExternalSemaSource.cpp`
   - 10 s `clang/lib/Sema/SemaHexagon.cpp`
   - 9 s `clang/lib/AST/ASTImporterLookupTable.cpp`

9. plan 1 (mean 27.3 s, slowest / mean 3.1):
   - 85 s `clang/lib/Sema/SemaExpr.cpp`
   - 81 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 76 s `clang/lib/Sema/SemaTemplate.cpp`
   - 76 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 73 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 73 s `clang/lib/Sema/SemaTemplateDeduction.cpp`
   - 72 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 72 s `clang/lib/Sema/SemaDeclAttr.cpp`
   - 71 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 70 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`

10. plain map (mean 15.5 s, slowest / mean 3.4):
   - 53 s `clang/unittests/AST/ASTImporterTest.cpp`
   - 49 s `clang/lib/Sema/SemaExpr.cpp`
   - 47 s `clang/lib/Sema/SemaOpenMP.cpp`
   - 42 s `clang/lib/Sema/SemaTemplateInstantiate.cpp`
   - 41 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 41 s `clang/lib/Sema/SemaExprCXX.cpp`
   - 39 s `clang/lib/Sema/SemaTemplate.cpp`
   - 38 s `clang/unittests/AST/ASTImporterVisibilityTest.cpp`
   - 38 s `clang/lib/Sema/SemaTemplateDeductionGuide.cpp`
   - 37 s `clang/lib/Sema/SemaTemplateDeduction.cpp`

11. judgment 1 (mean 16.1 s, slowest / mean 3.4):
   - 55 s `clang/unittests/Basic/SarifTest.cpp`
   - 45 s `clang/unittests/AST/CommentLexer.cpp`
   - 42 s `clang/lib/Basic/Sarif.cpp`
   - 40 s `clang/unittests/Basic/FileManagerTest.cpp`
   - 39 s `clang/lib/Basic/SourceManager.cpp`
   - 38 s `clang/lib/Basic/Diagnostic.cpp`
   - 35 s `clang/lib/Basic/SourceLocation.cpp`
   - 35 s `clang/lib/AST/CommentLexer.cpp`
   - 32 s `clang/lib/Sema/SemaDeclCXX.cpp`
   - 32 s `clang/lib/Sema/SemaExpr.cpp`

12. judgment 2 (mean 13.9 s, slowest / mean 3.6):
   - 49 s `clang/unittests/Basic/SarifTest.cpp`
   - 38 s `clang/lib/Basic/SourceManager.cpp`
   - 38 s `clang/unittests/AST/CommentLexer.cpp`
   - 37 s `clang/unittests/Basic/FileManagerTest.cpp`
   - 36 s `clang/lib/Basic/Sarif.cpp`
   - 32 s `clang/unittests/Basic/DarwinSDKInfoTest.cpp`
   - 31 s `clang/lib/Basic/Diagnostic.cpp`
   - 31 s `clang/unittests/AST/CommentTextTest.cpp`
   - 31 s `clang/lib/Basic/SourceLocation.cpp`
   - 30 s `clang/lib/Sema/SemaExpr.cpp`
