readers 1242, judged 1242, not judged 0

| Readers | The image | Verdict of the comparison | Outcome digest |
|---|---|---|---|
| 1222 | parses | mismatch | equal |
| 10 | parses | verified | equal |
| 7 | parses | mismatch | equal_in_core |
| 2 | parses | unverifiable | equal |
| 1 | does not parse | none | unknown |

rows of the digests of the images that parse, live: {'equal': 7460322, 'equal_in_core': 14, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}; not live: {'equal': 0, 'equal_in_core': 0, 'different': 0, 'unknown': 72452726, 'added': 41500, 'removed': 0}

findings of the comparison, by kind: {'derived_indeterminate': 14155835, 'changed': 270543, 'derived_changed': 3368, 'added': 2062, 'removed': 1978, 'indeterminate': 6}

## Images that do not parse

| Images | First error | Place | The source says | Images by errors |
|---|---|---|---|---|
| 1 | reference to 'Value' is ambiguous | `unittests/Analysis/FlowSensitive/TransferTest.cpp:219` | `const Value *FooVal = Env.getValue(*FooLoc);` | `unittests/Analysis/FlowSensitive/TransferTest.cpp` 40 |

## Units whose digest is not equal, in full

* `unittests/ASTMatchers/ASTMatchersNodeTest.cpp`: equal_in_core; live rows {'equal': 25669, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::ast_matchers::ASTMatchersTestCUDA_HasAttrCUDA_Test::TestBody()`, `unittests/ASTMatchers/ASTMatchersNodeTest.cpp:185`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ASTMatchersTestCUDA, HasAttrCUDA) {`
* `unittests/Sema/GslOwnerPointerInference.cpp`: equal_in_core; live rows {'equal': 9772, 'equal_in_core': 3, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::OwnerPointer_BothHaveAttributes_Test::TestBody()`, `unittests/Sema/GslOwnerPointerInference.cpp:16`: equal_in_core; position False, name_text False, spelled_text True: `TEST(OwnerPointer, BothHaveAttributes) {`
  * function `clang::OwnerPointer_ForwardDeclOnly_Test::TestBody()`, `unittests/Sema/GslOwnerPointerInference.cpp:28`: equal_in_core; position False, name_text False, spelled_text True: `TEST(OwnerPointer, ForwardDeclOnly) {`
  * function `clang::OwnerPointer_LateForwardDeclOnly_Test::TestBody()`, `unittests/Sema/GslOwnerPointerInference.cpp:40`: equal_in_core; position False, name_text False, spelled_text True: `TEST(OwnerPointer, LateForwardDeclOnly) {`
* `unittests/AST/TypePrinterTest.cpp`: equal_in_core; live rows {'equal': 10666, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `TypePrinter_TemplateArgumentsSubstitution_Expressions_Test::TestBody()`, `unittests/AST/TypePrinterTest.cpp:174`: equal_in_core; position False, name_text False, spelled_text True: `TEST(TypePrinter, TemplateArgumentsSubstitution_Expressions) {`
* `unittests/ASTMatchers/ASTMatchersNarrowingTest.cpp`: equal_in_core; live rows {'equal': 24016, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::ast_matchers::ASTMatchersTest_HasAttr_Test::TestBody()`, `unittests/ASTMatchers/ASTMatchersNarrowingTest.cpp:424`: equal_in_core; position False, name_text False, spelled_text True: `TEST_P(ASTMatchersTest, HasAttr) {`
* `unittests/StaticAnalyzer/ParamRegionTest.cpp`: equal_in_core; live rows {'equal': 11316, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `clang::ento::(anonymous namespace)::ParamRegionTestConsumer::checkForSameParamRegions(clang::ento::MemRegionManager &, const clang::StackFrameContext *, const clang::ParmVarDecl *)`, `unittests/StaticAnalyzer/ParamRegionTest.cpp:19`: equal_in_core; position False, name_text False, spelled_text True: `void checkForSameParamRegions(MemRegionManager &MRMgr,`
* `unittests/AST/AttrTest.cpp`: equal_in_core; live rows {'equal': 10428, 'equal_in_core': 1, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `(anonymous namespace)::Attr_RegularKeywordAttribute_Test::TestBody()`, `unittests/AST/AttrTest.cpp:171`: equal_in_core; position False, name_text False, spelled_text True: `TEST(Attr, RegularKeywordAttribute) {`
* `unittests/Sema/ExternalSemaSourceTest.cpp`: equal_in_core; live rows {'equal': 6311, 'equal_in_core': 6, 'different': 0, 'unknown': 0, 'added': 0, 'removed': 0}
  * function `(anonymous namespace)::ExternalSemaSource_DiagCheck_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:225`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, DiagCheck) {`
  * function `(anonymous namespace)::ExternalSemaSource_FirstDiagnoserTaken_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:303`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, FirstDiagnoserTaken) {`
  * function `(anonymous namespace)::ExternalSemaSource_ExternalTypoCorrectionPrioritized_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:237`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, ExternalTypoCorrectionPrioritized) {`
  * function `(anonymous namespace)::ExternalSemaSource_TryOtherTacticsBeforeDiagnosing_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:287`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, TryOtherTacticsBeforeDiagnosing) {`
  * function `(anonymous namespace)::ExternalSemaSource_ExternalDelayedTypoCorrection_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:271`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, ExternalDelayedTypoCorrection) {`
  * function `(anonymous namespace)::ExternalSemaSource_ExternalTypoCorrectionOrdering_Test::TestBody()`, `unittests/Sema/ExternalSemaSourceTest.cpp:252`: equal_in_core; position False, name_text False, spelled_text True: `TEST(ExternalSemaSource, ExternalTypoCorrectionOrdering) {`

## Readers that the comparison could not check

* `lib/Driver/ToolChains/Gnu.cpp` (digest equal): pre-image: its digests are not those of the map shard (first: declared lib/Driver/ToolChains/Gnu.h; 1 differ) / declared lib/Driver/ToolChains/Gnu.h: 82b14fb4ff637dba3590460c02fa0c26878cd1885621a1c643207c967344dc12 (117 units, 0 indeterminate) in the map shard, 37c25f656f6a02b936f102d16a14c89ccac04e86823ef5a999c906fc1e2f97c3 (117 units, 0 indeterminate) in this job
* `lib/Sema/ParsedAttr.cpp` (digest equal): pre-image: its digests are not those of the map shard (first: derived build/tools/clang/include/clang/Sema/AttrParsedAttrImpl.inc; 1 differ) / derived build/tools/clang/include/clang/Sema/AttrParsedAttrImpl.inc: 84ea038e677c06d259069019c5c89da52a1c992e4e87cdc26e7eff052f8cb0de (2524 units, 0 indeterminate) in the map shard, 7e39231ca6acb40469199cbaaba307b1c35d6c015b7f2d4dc6c0551351e46224 (2524 units, 0 indeterminate) in this job

## Readers without a stored verdict, by folder


