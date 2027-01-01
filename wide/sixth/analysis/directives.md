directives that name `clang` with a record: 928

| Directives | The image | What their records show |
|---|---|---|
| 918 | retargeted | nothing that stays |
| 9 | kept | the list has a namespace with a stayer: clang::dataflow |
| 1 | kept | the list is not exact: Unknown { reasons: [DependentName] } |

the kept ones (at most 40):

* `src/clang/lib/AST/ExprConstShared.h:24`: the list is not exact: Unknown { reasons: [DependentName] }
* `src/clang/unittests/Analysis/FlowSensitive/ASTOpsTest.cpp:17`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/ChromiumCheckModelTest.cpp:24`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/DataflowEnvironmentTest.cpp:28`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/SignAnalysisTest.cpp:31`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/SimplifyConstraintsTest.cpp:17`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp:12`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp:40`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/TypeErasedDataflowAnalysisTest.cpp:44`: the list has a namespace with a stayer: clang::dataflow
* `src/clang/unittests/Analysis/FlowSensitive/UncheckedOptionalAccessModelTest.cpp:27`: the list has a namespace with a stayer: clang::dataflow

the stayers in those namespaces: `clang::dataflow::test::SolverTest`, `clang::dataflow::test::gtest_suite_SolverTest_::gtest_AllTests_`

records with something that stays or is not known found through the directive: {'retargeted': 655, 'kept': 12}

other namespaces in the lists, by records: retargeted `clang::ento` 153, retargeted `clang::diag` 122, retargeted `clang::CodeGen` 61, retargeted `clang::tok` 54, retargeted `clang::tooling` 51, retargeted `clang::Builtin` 42, retargeted `clang::SrcMgr` 29, retargeted `clang::sema` 28, retargeted `clang::ast_matchers` 23, retargeted `clang::driver` 21, retargeted `clang::attr` 19, retargeted `clang::serialization` 18, retargeted `clang::arcmt` 18, retargeted `clang::ObjCPropertyAttribute` 13, retargeted `clang::concepts` 10, retargeted `clang::cxtu` 10, retargeted `clang::syntax` 9, kept `clang::ast_matchers` 9, retargeted `clang::cxstring` 9, retargeted `clang::frontend` 8

0 different entities that the plan does not know, by the directives that find them:

| Directives | Entity |
|---|---|
