errors stored: 13044, of 742 images

| First error | Images | No error stored but those that say `clang` is gone | Also a kept directive |
|---|---|---|---|
| a kept directive | 624 | 572 | 624 |
| the macro place | 116 | 102 | 46 |
| another | 2 | 1 | 1 |

## Every item of a kind that has at most 20 items

| Kind | Images | Place | Text |
|---|---|---|---|
| `sema_no_member` | 117 | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410` | no member named 'clang' in the global namespace |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:46` | reference to 'Diagnostic' is ambiguous |
| `sema_no_member` | 117 | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:370` | no member named 'clang' in the global namespace |
| `sema_redefinition_different_kind` | 1 | `src/clang/lib/AST/Stmt.cpp:248` | redefinition of 'implements_children' as different kind of symbol |
| `sema_expected_class_or_namespace` | 1 | `src/clang/lib/AST/Stmt.cpp:248` | 'children_t' (aka 'llvm::iterator_range<StmtIterator> ()') is not a class, namespace, or enumeration |
| `parse_expected_semi_toplevel` | 1 | `src/clang/lib/AST/Stmt.cpp:248` | expected ';' after top level declarator |
| `sema_redefinition_different_kind` | 1 | `src/clang/lib/AST/Stmt.cpp:257` | redefinition of 'implements_getBeginLoc' as different kind of symbol |
| `sema_expected_class_or_namespace` | 1 | `src/clang/lib/AST/Stmt.cpp:257` | 'getBeginLoc_t' (aka '::llvm::SourceLocation () const') is not a class, namespace, or enumeration |
| `parse_expected_semi_toplevel` | 1 | `src/clang/lib/AST/Stmt.cpp:257` | expected ';' after top level declarator |
| `sema_redefinition_different_kind` | 1 | `src/clang/lib/AST/Stmt.cpp:264` | redefinition of 'implements_getEndLoc' as different kind of symbol |
| `sema_expected_class_or_namespace` | 1 | `src/clang/lib/AST/Stmt.cpp:264` | 'getLocEnd_t' (aka '::llvm::SourceLocation () const') is not a class, namespace, or enumeration |
| `parse_expected_semi_toplevel` | 1 | `src/clang/lib/AST/Stmt.cpp:264` | expected ';' after top level declarator |
| `sema_ref_non_value` | 1 | `src/clang/lib/AST/Stmt.cpp:267` | 'implements_children' does not refer to a value |
| `sema_ref_non_value` | 1 | `src/clang/lib/AST/Stmt.cpp:269` | 'implements_getBeginLoc' does not refer to a value |
| `sema_ref_non_value` | 1 | `src/clang/lib/AST/Stmt.cpp:271` | 'implements_getEndLoc' does not refer to a value |
| `sema_init_not_base` | 1 | `src/clang/lib/AST/Type.cpp:1351` | type 'BaseType' (aka 'SimpleTransformVisitor<SubstObjCTypeArgsVisitor>') is not a direct or virtual base of 'SubstObjCTypeArgsVisitor' |
| `sema_member_call_without_object` | 1 | `src/clang/lib/AST/Type.cpp:1419` | call to non-static member function without an object argument |
| `sema_member_call_without_object` | 1 | `src/clang/lib/AST/Type.cpp:1468` | call to non-static member function without an object argument |
| `sema_member_call_without_object` | 1 | `src/clang/lib/AST/Type.cpp:1512` | call to non-static member function without an object argument |
| `sema_member_call_without_object` | 1 | `src/clang/lib/AST/Type.cpp:1516` | call to non-static member function without an object argument |
| `sema_init_not_base` | 1 | `src/clang/lib/AST/Type.cpp:1556` | type 'BaseType' (aka 'SimpleTransformVisitor<StripObjCKindOfTypeVisitor>') is not a direct or virtual base of 'StripObjCKindOfTypeVisitor' |
| `sema_member_call_without_object` | 1 | `src/clang/lib/AST/Type.cpp:1560` | call to non-static member function without an object argument |
| `sema_no_member` | 1 | `src/clang/lib/AST/Type.cpp:1610` | no member named 'recurse' in 'SubstObjCTypeArgsVisitor' |
| `sema_no_member` | 1 | `src/clang/lib/AST/Type.cpp:1626` | no member named 'recurse' in 'StripObjCKindOfTypeVisitor' |
| `sema_redefinition_different_type` | 1 | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1081` | redefinition of 'hasElementTypeLoc' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<TypeLoc, llvm::ast_matchers::internal::TypeLocMatcherhasElementTypeGett |
| `sema_redefinition_different_type` | 1 | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1081` | redefinition of 'hasElementType' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<QualType, llvm::ast_matchers::internal::TypeMatcherhasElementTypeGetter, l |
| `sema_redefinition_different_type` | 1 | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1084` | redefinition of 'hasValueTypeLoc' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<TypeLoc, llvm::ast_matchers::internal::TypeLocMatcherhasValueTypeGetter,  |
| `sema_redefinition_different_type` | 1 | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1084` | redefinition of 'hasValueType' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<QualType, llvm::ast_matchers::internal::TypeMatcherhasValueTypeGetter, llvm: |
| `sema_redefinition_different_type` | 1 | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1086` | redefinition of 'pointeeLoc' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<TypeLoc, llvm::ast_matchers::internal::TypeLocMatcherpointeeGetter, llvm::ast_ |
| `sema_redefinition_different_type` | 1 | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1087` | redefinition of 'pointee' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<QualType, llvm::ast_matchers::internal::TypeMatcherpointeeGetter, llvm::ast_match |
| `sema_assign_incompatible` | 1 | `src/clang/lib/Analysis/CalledOnceCheck.cpp:202` | assigning to 'Kind' from incompatible type 'int' |
| `sema_unexpected_typedef_ident` | 1 | `src/clang/lib/Analysis/ExprMutationAnalyzer.cpp:636` | unexpected type name 'Expr': expected expression |
| `sema_unexpected_typedef_ident` | 1 | `src/clang/lib/Analysis/ExprMutationAnalyzer.cpp:637` | unexpected type name 'FunctionDecl': expected expression |
| `sema_unexpected_typedef_ident` | 1 | `src/clang/lib/Analysis/ExprMutationAnalyzer.cpp:641` | unexpected type name 'ParmVarDecl': expected expression |
| `sema_ovl_no_viable_function_in_call` | 1 | `src/clang/lib/Driver/SanitizerArgs.cpp:608` | no matching function for call to 'toString' |
| `sema_ovl_no_viable_function_in_call` | 1 | `src/clang/lib/Driver/SanitizerArgs.cpp:646` | no matching function for call to 'toString' |
| `sema_ovl_no_viable_function_in_call` | 1 | `src/clang/lib/Driver/SanitizerArgs.cpp:661` | no matching function for call to 'toString' |
| `sema_ovl_no_viable_function_in_call` | 1 | `src/clang/lib/Driver/SanitizerArgs.cpp:1229` | no matching function for call to 'toString' |
| `sema_ovl_no_viable_function_in_call` | 1 | `src/clang/lib/Driver/SanitizerArgs.cpp:1233` | no matching function for call to 'toString' |
| `sema_ovl_no_viable_function_in_call` | 1 | `src/clang/lib/Driver/SanitizerArgs.cpp:1237` | no matching function for call to 'toString' |
| `sema_no_member` | 1 | `src/clang/lib/Sema/SemaAPINotes.cpp:178` | no member named 'value' in '(anonymous namespace)::AttrKindFor<llvm::AvailabilityAttr>' |
| `sema_no_member` | 1 | `src/clang/lib/Sema/SemaAPINotes.cpp:178` | no member named 'value' in '(anonymous namespace)::AttrKindFor<llvm::CFUnknownTransferAttr>' |
| `sema_no_member` | 1 | `src/clang/lib/Sema/SemaAPINotes.cpp:178` | no member named 'value' in '(anonymous namespace)::AttrKindFor<llvm::UnavailableAttr>' |
| `sema_ovl_no_viable_function_in_call` | 1 | `src/clang/lib/Sema/SemaLookup.cpp:4529` | no matching function for call to 'abs' |
| `sema_no_member` | 1 | `src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountChecker.cpp:20` | no member named 'clang' in the global namespace |
| `sema_no_member` | 1 | `src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountDiagnostics.cpp:21` | no member named 'clang' in the global namespace |
| `sema_member_call_without_object` | 1 | `src/clang/lib/StaticAnalyzer/Core/RangeConstraintManager.cpp:2117` | call to non-static member function without an object argument |
| `sema_invalid_operands` | 1 | `src/clang/lib/Tooling/DependencyScanning/DependencyScanningWorker.cpp:304` | invalid operands to binary expression ('llvm::tooling::dependencies::ScanningOptimizations' and 'ScanningOptimizations') |
| `sema_invalid_operands` | 1 | `src/clang/lib/Tooling/DependencyScanning/DependencyScanningWorker.cpp:341` | invalid operands to binary expression ('llvm::tooling::dependencies::ScanningOptimizations' and 'ScanningOptimizations') |
| `sema_invalid_operands` | 1 | `src/clang/lib/Tooling/DependencyScanning/ModuleDepCollector.cpp:37` | invalid operands to binary expression ('llvm::tooling::dependencies::ScanningOptimizations' and 'ScanningOptimizations') |
| `sema_invalid_operands` | 1 | `src/clang/lib/Tooling/DependencyScanning/ModuleDepCollector.cpp:61` | invalid operands to binary expression ('llvm::tooling::dependencies::ScanningOptimizations' and 'ScanningOptimizations') |
| `sema_invalid_operands` | 1 | `src/clang/tools/clang-scan-deps/ClangScanDeps.cpp:173` | invalid operands to binary expression ('llvm::tooling::dependencies::ScanningOptimizations' and 'llvm::tooling::dependencies::ScanningOptimizations') |
| `sema_invalid_operands` | 1 | `src/clang/tools/libclang/CIndex.cpp:6472` | invalid operands to binary expression ('CXCursor' and 'CXCursor') |
| `sema_invalid_operands` | 1 | `src/clang/tools/libclang/CIndex.cpp:7200` | invalid operands to binary expression ('CXCursor' and 'CXCursor') |
| `sema_invalid_operands` | 1 | `src/clang/tools/libclang/CIndex.cpp:7690` | invalid operands to binary expression ('const CXCursor' and 'CXCursor') |
| `parse_expected_lparen_after_type` | 1 | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp:7197` | expected '(' for function-style cast or type construction |
| `parse_expected_lparen_after_type` | 1 | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp:7198` | expected '(' for function-style cast or type construction |
| `sema_auto_var_in_own_initializer` | 1 | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp:7200` | variable 'Call1' declared with deduced type 'auto *' cannot appear in its own initializer |
| `sema_auto_var_in_own_initializer` | 1 | `src/clang/unittests/Analysis/FlowSensitive/TransferTest.cpp:7201` | variable 'Call2' declared with deduced type 'auto *' cannot appear in its own initializer |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:51` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:52` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:125` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:134` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:138` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:146` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:176` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:189` | reference to 'Diagnostic' is ambiguous |
| `sema_ambiguous_reference` | 1 | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:205` | reference to 'Diagnostic' is ambiguous |
| `sema_auto_var_in_own_initializer` | 1 | `src/clang/unittests/Tooling/RangeSelectorTest.cpp:55` | variable 'Matches' declared with deduced type 'auto' cannot appear in its own initializer |
| `sema_template_implicit_instantiate_undefined` | 1 | `src/llvm/include/llvm/Support/YAMLTraits.h:1172` | implicit instantiation of undefined template 'llvm::yaml::MissingTrait<std::vector<llvm::driver::MultilibSet::FlagMatcher>>' |

## Readers by folder of clang

| Folder | Accepted | Not parsed |
|---|---|---|
| `lib` | 351 | 553 |
| `unittests` | 118 | 148 |
| `tools` | 28 | 35 |
| `examples` | 0 | 6 |
| `clang` | 3 | 0 |
