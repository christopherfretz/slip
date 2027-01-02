readers 1342, judged 1342, not judged 0

| Readers | The image | Verdict of the comparison | Outcome digest |
|---|---|---|---|
| 1317 | parses | mismatch | equal |
| 18 | parses | verified | equal |
| 7 | parses | mismatch | equal_in_core |

rows of the digests of the images that parse, live: {'equal': 7494022, 'equal_in_core': 14, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}; not live: {'equal': 0, 'equal_in_core': 0, 'different': 0, 'unknown': 74710142, 'added': 41617, 'removed': 0}

findings of the comparison, by kind: {'derived_indeterminate': 14591701, 'changed': 271307, 'derived_changed': 3385, 'added': 2068, 'removed': 1984, 'indeterminate': 11}

## Images that do not parse

| Images | First error | Place | The source says | Images by errors |
|---|---|---|---|---|

## Units whose digest is not equal, in full

* `unittests/Sema/GslOwnerPointerInference.cpp`: equal_in_core; live rows {'equal': 9772, 'equal_in_core': 3, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::OwnerPointer_BothHaveAttributes_Test::TestBody()`, `unittests/Sema/GslOwnerPointerInference.cpp:16`: equal_in_core; position False, name_text False, spelled_text True: `TEST(OwnerPointer, BothHaveAttributes) {`
  * function `clang::OwnerPointer_ForwardDeclOnly_Test::TestBody()`, `unittests/Sema/GslOwnerPointerInference.cpp:28`: equal_in_core; position False, name_text False, spelled_text True: `TEST(OwnerPointer, ForwardDeclOnly) {`
  * function `clang::OwnerPointer_LateForwardDeclOnly_Test::TestBody()`, `unittests/Sema/GslOwnerPointerInference.cpp:40`: equal_in_core; position False, name_text False, spelled_text True: `TEST(OwnerPointer, LateForwardDeclOnly) {`
* `unittests/StaticAnalyzer/ParamRegionTest.cpp`: equal_in_core; live rows {'equal': 11316, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::ento::(anonymous namespace)::ParamRegionTestConsumer::checkForSameParamRegions(clang::ento::MemRegionManager &, const clang::StackFrameContext *, const clang::ParmVarDecl *)`, `unittests/StaticAnalyzer/ParamRegionTest.cpp:19`: equal_in_core; position False, name_text False, spelled_text True: `void checkForSameParamRegions(MemRegionManager &MRMgr,`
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
* `unittests/AST/AttrTest.cpp`: equal_in_core; live rows {'equal': 10428, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `(anonymous namespace)::Attr_RegularKeywordAttribute_Test::TestBody()`, `unittests/AST/AttrTest.cpp:171`: equal_in_core; position False, name_text False, spelled_text True: `TEST(Attr, RegularKeywordAttribute) {`

## Readers that the comparison could not check


## Readers without a stored verdict, by folder


