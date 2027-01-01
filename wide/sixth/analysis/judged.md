readers 1242, judged 938, not judged 304

| Readers | The image | Verdict of the comparison | Outcome digest |
|---|---|---|---|
| 905 | parses | mismatch | equal |
| 16 | does not parse | none | unknown |
| 10 | parses | verified | equal |
| 5 | parses | mismatch | equal_in_core |
| 2 | parses | unverifiable | equal |

rows of the digests of the images that parse, live: {'equal': 5803600, 'equal_in_core': 10, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}; not live: {'equal': 0, 'equal_in_core': 0, 'different': 0, 'unknown': 52937357, 'added': 28751, 'removed': 0}

findings of the comparison, by kind: {'derived_indeterminate': 10435808, 'changed': 193503, 'derived_changed': 2370, 'added': 1578, 'removed': 1500, 'indeterminate': 5}

## Images that do not parse

| Images | First error | Place | The source says | Images by errors |
|---|---|---|---|---|
| 4 | expected namespace name | `lib/AST/ExprConstShared.h:24` | `using namespace clang;` | `lib/AST/Interp/Context.cpp` 1, `lib/AST/Interp/EvalEmitter.cpp` 1, `lib/AST/Interp/Interp.cpp` 1, `lib/AST/Interp/InterpBuiltin.cpp` 1 |
| 1 | expected namespace name | `lib/AST/ExprConstShared.h:24` | `using namespace clang;` | `lib/AST/ExprConstant.cpp` 1 |
| 1 | expected namespace name | `unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp:24` | `using namespace clang;` | `unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp` 3 |
| 1 | expected namespace name | `unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp:28` | `using namespace clang;` | `unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp` 2 |
| 1 | expected namespace name | `unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp:31` | `using namespace clang;` | `unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp` 7 |
| 1 | expected namespace name | `unittests/Analysis/FlowSensitive/TestingSupportTest.cpp:12` | `using namespace clang;` | `unittests/Analysis/FlowSensitive/TestingSupportTest.cpp` 3 |
| 1 | expected namespace name | `unittests/Analysis/FlowSensitive/TransferTest.cpp:40` | `using namespace clang;` | `unittests/Analysis/FlowSensitive/TransferTest.cpp` 77 |
| 1 | expected namespace name | `unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp:44` | `using namespace clang;` | `unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp` 14 |
| 1 | expected namespace name | `unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp:27` | `using namespace clang;` | `unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp` 3 |
| 1 | no matching function for call to 'toString' | `lib/Driver/SanitizerArgs.cpp:608` | `<< ("-fno-sanitize-trap=" + toString(S)) << TC.getTriple().str();` | `lib/Driver/SanitizerArgs.cpp` 6 |
| 1 | reference to 'Value' is ambiguous | `tools/clang-scan-deps/ClangScanDeps.cpp:504` | `OS << llvm::formatv("{0:2}\n", Value(std::move(Output)));` | `tools/clang-scan-deps/ClangScanDeps.cpp` 4 |
| 1 | reference to 'Value' is ambiguous | `tools/libclang/CXExtractAPI.cpp:103` | `OS << llvm::formatv("{0}", Value(std::move(Obj)));` | `tools/libclang/CXExtractAPI.cpp` 2 |
| 1 | reference to 'deref' is ambiguous | `unittests/Tooling/StencilTest.cpp:288` | `testExpr(Id, "int *x; x;", deref(Id), "*x");` | `unittests/Tooling/StencilTest.cpp` 9 |

## Units whose digest is not equal, in full

* `unittests/AST/AttrTest.cpp`: equal_in_core; live rows {'equal': 10428, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `(anonymous namespace)::Attr_RegularKeywordAttribute_Test::TestBody()`, `unittests/AST/AttrTest.cpp:171`: equal_in_core; position False, name_text False, spelled_text True: `TEST(Attr, RegularKeywordAttribute) {`
* `unittests/ASTMatchers/ASTMatchersNodeTest.cpp`: equal_in_core; live rows {'equal': 25669, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::ast_matchers::ASTMatchersTestCUDA_HasAttrCUDA_Test::TestBody()`, `unittests/ASTMatchers/ASTMatchersNodeTest.cpp:185`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ASTMatchersTestCUDA, HasAttrCUDA) {`
* `unittests/AST/TypePrinterTest.cpp`: equal_in_core; live rows {'equal': 10666, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `TypePrinter_TemplateArgumentsSubstitution_Expressions_Test::TestBody()`, `unittests/AST/TypePrinterTest.cpp:174`: equal_in_core; position False, name_text False, spelled_text True: `TEST(TypePrinter, TemplateArgumentsSubstitution_Expressions) {`
* `unittests/Sema/ExternalSemaSourceTest.cpp`: equal_in_core; live rows {'equal': 6311, 'equal_in_core': 6, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `(anonymous namespace)::ExternalSemaSource_DiagCheck_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:225`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, DiagCheck) {`
  * function `(anonymous namespace)::ExternalSemaSource_FirstDiagnoserTaken_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:303`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, FirstDiagnoserTaken) {`
  * function `(anonymous namespace)::ExternalSemaSource_ExternalTypoCorrectionPrioritized_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:237`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, ExternalTypoCorrectionPrioritized) {`
  * function `(anonymous namespace)::ExternalSemaSource_TryOtherTacticsBeforeDiagnosing_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:287`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, TryOtherTacticsBeforeDiagnosing) {`
  * function `(anonymous namespace)::ExternalSemaSource_ExternalDelayedTypoCorrection_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:271`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, ExternalDelayedTypoCorrection) {`
  * function `(anonymous namespace)::ExternalSemaSource_ExternalTypoCorrectionOrdering_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:252`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, ExternalTypoCorrectionOrdering) {`
* `unittests/ASTMatchers/ASTMatchersNarrowingTest.cpp`: equal_in_core; live rows {'equal': 24016, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::ast_matchers::ASTMatchersTest_HasAttr_Test::TestBody()`, `unittests/ASTMatchers/ASTMatchersNarrowingTest.cpp:424`: equal_in_core; position False, name_text False, spelled_text True: `TEST_P(ASTMatchersTest, HasAttr) {`

## Readers that the comparison could not check

* `lib/Driver/ToolChains/Gnu.cpp` (digest equal): pre-image: its digests are not those of the map shard (first: declared lib/Driver/ToolChains/Gnu.h; 1 differ) / declared lib/Driver/ToolChains/Gnu.h: 82b14fb4ff637dba3590460c02fa0c26878cd1885621a1c643207c967344dc12 (117 units, 0 indeterminate) in the map shard, 37c25f656f6a02b936f102d16a14c89ccac04e86823ef5a999c906fc1e2f97c3 (117 units, 0 indeterminate) in this job
* `lib/Sema/ParsedAttr.cpp` (digest equal): pre-image: its digests are not those of the map shard (first: derived build/tools/clang/include/clang/Sema/AttrParsedAttrImpl.inc; 1 differ) / derived build/tools/clang/include/clang/Sema/AttrParsedAttrImpl.inc: 84ea038e677c06d259069019c5c89da52a1c992e4e87cdc26e7eff052f8cb0de (2524 units, 0 indeterminate) in the map shard, 7e39231ca6acb40469199cbaaba307b1c35d6c015b7f2d4dc6c0551351e46224 (2524 units, 0 indeterminate) in this job

## Readers without a stored verdict, by folder

`lib/StaticAnalyzer` 54, `unittests/Tooling` 34, `lib/AST` 26, `lib/Tooling` 17, `lib/Analysis` 15, `lib/Basic` 15, `lib/CodeGen` 13, `unittests/Analysis` 12, `unittests/StaticAnalyzer` 12, `lib/Driver` 10, `unittests/AST` 10, `tools/libclang` 8, `unittests/Frontend` 8, `lib/ARCMigrate` 7, `lib/Sema` 7, `lib/Frontend` 6, `unittests/Serialization` 4, `lib/ExtractAPI` 3, `lib/Lex` 3, `tools/diagtool` 3, `unittests/Interpreter` 3, `unittests/Sema` 3, `lib/InstallAPI` 2, `lib/Interpreter` 2, `lib/Serialization` 2, `unittests/Basic` 2, `unittests/CodeGen` 2, `unittests/Driver` 2, `unittests/Format` 2, `unittests/InstallAPI` 2, `unittests/Lex` 2, `examples/AnnotateFunctions` 1, `examples/Attribute` 1, `examples/LLVMPrintFunctionNames` 1, `examples/PluginsOrder` 1, `examples/PrintFunctionNames` 1, `lib/DirectoryWatcher` 1, `lib/Index` 1, `lib/IndexSerialization` 1, `lib/Rewrite` 1, `tools/apinotes-test` 1, `tools/clang-fuzzer` 1, `unittests/Rewrite` 1, `unittests/libclang` 1
