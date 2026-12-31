# `clang::isDigit` and `clang::isHexDigit` in one run: the readers not accepted

130 readers not accepted; 2091501 findings. Of the 8320 listed (at most 64 a reader): 8320 with equal pre and post hashes.

Findings of a reason other than a substitution: 1 in each of 127 readers, 3 in each of 3 readers.

Why the rule for fresh names does not hold:

- 127 readers: all four conditions hold, but the rule decided no keys: it takes a reader only when every finding is a substitution; other reasons here: `unaccounted.kiln.spec_row_miss`
- 3 readers: all four conditions hold, but the rule decided no keys: it takes a reader only when every finding is a substitution; other reasons here: `unaccounted.kiln.spec_row_miss`, `unaccounted.paramdata.flags_default_arg_pending`

| Reason, all findings | Findings |
|---|---:|
| `unaccounted.substitution.unaccounted` | 2083319 |
| `unaccounted.substitution.row_unresolved` | 7786 |
| `unaccounted.substitution.unkeyed` | 260 |
| `unaccounted.kiln.spec_row_miss` | 130 |
| `unaccounted.paramdata.flags_default_arg_pending` | 6 |

| Kind, listed findings only | Reason | Findings |
|---|---|---:|
| `derived_indeterminate` | `unaccounted substitution/unaccounted` | 8057 |
| `derived_indeterminate` | `unaccounted substitution/unkeyed` | 260 |
| `indeterminate` | `unaccounted ParamData/flags-default-arg-pending` | 3 |

Not waived: rule `r3`, reason `unaccounted substitution/row-unresolved`: 7786 keys of the kind satisfaction

| Reader | Findings | By reason | Keys not waived |
|---|---:|---|---|
| `examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp` | 29911 | substitution.unaccounted 29832; substitution.row_unresolved 74; paramdata.flags_default_arg_pending 2; substitution.unkeyed 2; kiln.spec_row_miss 1 | 74 satisfaction |
| `lib/Analysis/plugins/CheckerDependencyHandling/CheckerDependencyHandling.cpp` | 14427 | substitution.unaccounted 14366; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/Analysis/plugins/CheckerOptionHandling/CheckerOptionHandling.cpp` | 14427 | substitution.unaccounted 14366; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/Analysis/plugins/SampleAnalyzer/MainCallChecker.cpp` | 14584 | substitution.unaccounted 14523; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/CodeGen/BackendUtil.cpp` | 29658 | substitution.unaccounted 29586; substitution.row_unresolved 67; paramdata.flags_default_arg_pending 2; substitution.unkeyed 2; kiln.spec_row_miss 1 | 67 satisfaction |
| `lib/CodeGen/CodeGenAction.cpp` | 36350 | substitution.unaccounted 36266; substitution.row_unresolved 79; paramdata.flags_default_arg_pending 2; substitution.unkeyed 2; kiln.spec_row_miss 1 | 79 satisfaction |
| `lib/StaticAnalyzer/Checkers/AnalysisOrderChecker.cpp` | 14506 | substitution.unaccounted 14445; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ArrayBoundChecker.cpp` | 14493 | substitution.unaccounted 14432; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ArrayBoundCheckerV2.cpp` | 15399 | substitution.unaccounted 15338; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/BasicObjCFoundationChecks.cpp` | 15296 | substitution.unaccounted 15231; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/BitwiseShiftChecker.cpp` | 15348 | substitution.unaccounted 15287; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/BlockInCriticalSectionChecker.cpp` | 14948 | substitution.unaccounted 14883; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/BoolAssignmentChecker.cpp` | 14491 | substitution.unaccounted 14430; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/BuiltinFunctionChecker.cpp` | 14570 | substitution.unaccounted 14505; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/CStringChecker.cpp` | 15526 | substitution.unaccounted 15461; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/CStringSyntaxChecker.cpp` | 15353 | substitution.unaccounted 15292; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CXXDeleteChecker.cpp` | 14698 | substitution.unaccounted 14637; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CXXSelfAssignmentChecker.cpp` | 14424 | substitution.unaccounted 14363; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CallAndMessageChecker.cpp` | 14947 | substitution.unaccounted 14886; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CastSizeChecker.cpp` | 14455 | substitution.unaccounted 14394; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CastToStructChecker.cpp` | 16325 | substitution.unaccounted 16264; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CastValueChecker.cpp` | 14817 | substitution.unaccounted 14752; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/CheckObjCDealloc.cpp` | 15162 | substitution.unaccounted 15101; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CheckPlacementNew.cpp` | 14750 | substitution.unaccounted 14689; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/CheckerDocumentation.cpp` | 14389 | substitution.unaccounted 14328; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ChrootChecker.cpp` | 14647 | substitution.unaccounted 14582; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/CloneChecker.cpp` | 15194 | substitution.unaccounted 15133; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ContainerModeling.cpp` | 15132 | substitution.unaccounted 15067; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/ConversionChecker.cpp` | 14466 | substitution.unaccounted 14405; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/DebugCheckers.cpp` | 17321 | substitution.unaccounted 17260; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/DebugContainerModeling.cpp` | 14753 | substitution.unaccounted 14688; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/DebugIteratorModeling.cpp` | 14687 | substitution.unaccounted 14622; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/DereferenceChecker.cpp` | 14905 | substitution.unaccounted 14844; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/DivZeroChecker.cpp` | 14544 | substitution.unaccounted 14483; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/DynamicTypeChecker.cpp` | 14629 | substitution.unaccounted 14568; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/DynamicTypePropagation.cpp` | 16868 | substitution.unaccounted 16807; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/EnumCastOutOfRangeChecker.cpp` | 14854 | substitution.unaccounted 14793; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ErrnoChecker.cpp` | 14727 | substitution.unaccounted 14666; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ErrnoModeling.cpp` | 14779 | substitution.unaccounted 14714; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/ErrnoTesterChecker.cpp` | 14659 | substitution.unaccounted 14594; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/ExprInspectionChecker.cpp` | 15543 | substitution.unaccounted 15482; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/FixedAddressChecker.cpp` | 14451 | substitution.unaccounted 14390; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/FuchsiaHandleChecker.cpp` | 14884 | substitution.unaccounted 14823; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/GTestChecker.cpp` | 14512 | substitution.unaccounted 14451; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/GenericTaintChecker.cpp` | 16206 | substitution.unaccounted 16137; substitution.row_unresolved 66; substitution.unkeyed 2; kiln.spec_row_miss 1 | 66 satisfaction |
| `lib/StaticAnalyzer/Checkers/IdenticalExprChecker.cpp` | 16377 | substitution.unaccounted 16316; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/InnerPointerChecker.cpp` | 14892 | substitution.unaccounted 14827; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/InvalidatedIteratorChecker.cpp` | 14542 | substitution.unaccounted 14481; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/IteratorModeling.cpp` | 14974 | substitution.unaccounted 14909; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/IteratorRangeChecker.cpp` | 14713 | substitution.unaccounted 14648; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/LocalizationChecker.cpp` | 17231 | substitution.unaccounted 17169; substitution.row_unresolved 59; substitution.unkeyed 2; kiln.spec_row_miss 1 | 59 satisfaction |
| `lib/StaticAnalyzer/Checkers/MIGChecker.cpp` | 14885 | substitution.unaccounted 14820; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/MPI-Checker/MPIBugReporter.cpp` | 14768 | substitution.unaccounted 14707; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MPI-Checker/MPIChecker.cpp` | 14676 | substitution.unaccounted 14615; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MPI-Checker/MPIFunctionClassifier.cpp` | 14407 | substitution.unaccounted 14346; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MacOSKeychainAPIChecker.cpp` | 14890 | substitution.unaccounted 14829; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MacOSXAPIChecker.cpp` | 14812 | substitution.unaccounted 14751; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MallocChecker.cpp` | 20772 | substitution.unaccounted 20705; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `lib/StaticAnalyzer/Checkers/MismatchedIteratorChecker.cpp` | 14541 | substitution.unaccounted 14480; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/MmapWriteExecChecker.cpp` | 14660 | substitution.unaccounted 14595; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/MoveChecker.cpp` | 14880 | substitution.unaccounted 14819; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/NSAutoreleasePoolChecker.cpp` | 14562 | substitution.unaccounted 14501; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/NSErrorChecker.cpp` | 14753 | substitution.unaccounted 14692; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/NoReturnFunctionChecker.cpp` | 14479 | substitution.unaccounted 14418; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/NonNullParamChecker.cpp` | 14695 | substitution.unaccounted 14634; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/NonnullGlobalConstantsChecker.cpp` | 14400 | substitution.unaccounted 14339; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/NullabilityChecker.cpp` | 15238 | substitution.unaccounted 15177; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ObjCAtSyncChecker.cpp` | 14584 | substitution.unaccounted 14523; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ObjCContainersChecker.cpp` | 14628 | substitution.unaccounted 14567; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ObjCSelfInitChecker.cpp` | 14644 | substitution.unaccounted 14583; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ObjCSuperDeallocChecker.cpp` | 14692 | substitution.unaccounted 14631; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/PointerArithChecker.cpp` | 14648 | substitution.unaccounted 14587; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/PointerIterationChecker.cpp` | 18599 | substitution.unaccounted 18536; substitution.row_unresolved 60; substitution.unkeyed 2; kiln.spec_row_miss 1 | 60 satisfaction |
| `lib/StaticAnalyzer/Checkers/PointerSortingChecker.cpp` | 18727 | substitution.unaccounted 18664; substitution.row_unresolved 60; substitution.unkeyed 2; kiln.spec_row_miss 1 | 60 satisfaction |
| `lib/StaticAnalyzer/Checkers/PointerSubChecker.cpp` | 14521 | substitution.unaccounted 14460; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/PthreadLockChecker.cpp` | 15043 | substitution.unaccounted 14978; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/PutenvStackArrayChecker.cpp` | 14647 | substitution.unaccounted 14582; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountChecker.cpp` | 15447 | substitution.unaccounted 15386; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountDiagnostics.cpp` | 15243 | substitution.unaccounted 15182; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ReturnPointerRangeChecker.cpp` | 14518 | substitution.unaccounted 14457; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ReturnUndefChecker.cpp` | 14566 | substitution.unaccounted 14505; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ReturnValueChecker.cpp` | 14672 | substitution.unaccounted 14607; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/RunLoopAutoreleaseLeakChecker.cpp` | 18906 | substitution.unaccounted 18843; substitution.row_unresolved 60; substitution.unkeyed 2; kiln.spec_row_miss 1 | 60 satisfaction |
| `lib/StaticAnalyzer/Checkers/STLAlgorithmModeling.cpp` | 14598 | substitution.unaccounted 14533; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/SetgidSetuidOrderChecker.cpp` | 14713 | substitution.unaccounted 14648; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/SimpleStreamChecker.cpp` | 14782 | substitution.unaccounted 14717; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/SmartPtrChecker.cpp` | 14566 | substitution.unaccounted 14505; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/SmartPtrModeling.cpp` | 15374 | substitution.unaccounted 15309; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/StackAddrEscapeChecker.cpp` | 14670 | substitution.unaccounted 14609; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/StdLibraryFunctionsChecker.cpp` | 15692 | substitution.unaccounted 15631; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/StdVariantChecker.cpp` | 14805 | substitution.unaccounted 14740; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/StreamChecker.cpp` | 19975 | substitution.unaccounted 19908; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `lib/StaticAnalyzer/Checkers/StringChecker.cpp` | 14723 | substitution.unaccounted 14658; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/TaintTesterChecker.cpp` | 14447 | substitution.unaccounted 14386; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/TestAfterDivZeroChecker.cpp` | 14753 | substitution.unaccounted 14692; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/TraversalChecker.cpp` | 14515 | substitution.unaccounted 14454; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/TrustNonnullChecker.cpp` | 14541 | substitution.unaccounted 14480; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/TrustReturnsNonnullChecker.cpp` | 14475 | substitution.unaccounted 14414; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UndefBranchChecker.cpp` | 14562 | substitution.unaccounted 14501; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UndefCapturedBlockVarChecker.cpp` | 14530 | substitution.unaccounted 14469; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UndefResultChecker.cpp` | 14504 | substitution.unaccounted 14443; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UndefinedArraySubscriptChecker.cpp` | 14505 | substitution.unaccounted 14444; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UndefinedAssignmentChecker.cpp` | 14459 | substitution.unaccounted 14398; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UndefinedNewArraySizeChecker.cpp` | 14519 | substitution.unaccounted 14458; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UninitializedObject/UninitializedObjectChecker.cpp` | 18987 | substitution.unaccounted 18924; substitution.row_unresolved 60; substitution.unkeyed 2; kiln.spec_row_miss 1 | 60 satisfaction |
| `lib/StaticAnalyzer/Checkers/UninitializedObject/UninitializedPointee.cpp` | 14411 | substitution.unaccounted 14350; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UnixAPIChecker.cpp` | 14966 | substitution.unaccounted 14905; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/UnreachableCodeChecker.cpp` | 14428 | substitution.unaccounted 14367; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/VLASizeChecker.cpp` | 14531 | substitution.unaccounted 14470; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/ValistChecker.cpp` | 15078 | substitution.unaccounted 15013; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Checkers/VforkChecker.cpp` | 14686 | substitution.unaccounted 14625; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/VirtualCallChecker.cpp` | 14744 | substitution.unaccounted 14683; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Checkers/cert/InvalidPtrChecker.cpp` | 15044 | substitution.unaccounted 14979; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Core/CallDescription.cpp` | 14647 | substitution.unaccounted 14582; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Core/CallEvent.cpp` | 15165 | substitution.unaccounted 15100; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `lib/StaticAnalyzer/Core/CheckerContext.cpp` | 14424 | substitution.unaccounted 14363; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Core/CheckerManager.cpp` | 15249 | substitution.unaccounted 15188; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `lib/StaticAnalyzer/Core/LoopUnrolling.cpp` | 19597 | substitution.unaccounted 19534; substitution.row_unresolved 60; substitution.unkeyed 2; kiln.spec_row_miss 1 | 60 satisfaction |
| `unittests/Analysis/FlowSensitive/TestingSupportTest.cpp` | 22793 | substitution.unaccounted 22722; substitution.row_unresolved 68; substitution.unkeyed 2; kiln.spec_row_miss 1 | 68 satisfaction |
| `unittests/Interpreter/InterpreterExtensionsTest.cpp` | 26972 | substitution.unaccounted 26896; substitution.row_unresolved 73; substitution.unkeyed 2; kiln.spec_row_miss 1 | 73 satisfaction |
| `unittests/StaticAnalyzer/BugReportInterestingnessTest.cpp` | 23660 | substitution.unaccounted 23593; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `unittests/StaticAnalyzer/CallDescriptionTest.cpp` | 23717 | substitution.unaccounted 23650; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `unittests/StaticAnalyzer/CallEventTest.cpp` | 18334 | substitution.unaccounted 18273; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `unittests/StaticAnalyzer/ExprEngineVisitTest.cpp` | 18482 | substitution.unaccounted 18421; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `unittests/StaticAnalyzer/FalsePositiveRefutationBRVisitorTest.cpp` | 23657 | substitution.unaccounted 23590; substitution.row_unresolved 64; substitution.unkeyed 2; kiln.spec_row_miss 1 | 64 satisfaction |
| `unittests/StaticAnalyzer/IsCLibraryFunctionTest.cpp` | 21340 | substitution.unaccounted 21277; substitution.row_unresolved 60; substitution.unkeyed 2; kiln.spec_row_miss 1 | 60 satisfaction |
| `unittests/StaticAnalyzer/MemRegionDescriptiveNameTest.cpp` | 18563 | substitution.unaccounted 18498; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `unittests/StaticAnalyzer/NoStateChangeFuncVisitorTest.cpp` | 18869 | substitution.unaccounted 18804; substitution.row_unresolved 62; substitution.unkeyed 2; kiln.spec_row_miss 1 | 62 satisfaction |
| `unittests/StaticAnalyzer/RegisterCustomCheckersTest.cpp` | 19836 | substitution.unaccounted 19775; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |
| `unittests/StaticAnalyzer/TestReturnValueUnderConstruction.cpp` | 18366 | substitution.unaccounted 18305; substitution.row_unresolved 58; substitution.unkeyed 2; kiln.spec_row_miss 1 | 58 satisfaction |

## What refuses them

The same 130 readers as for `isASCII` and `Module`, with the same findings by the same reasons; Slip names both renames for each of
them. The cause is in [spec-row-miss.md](spec-row-miss.md).

`--write-unjudged` wrote two places, both of `isDigit` and none of `isHexDigit`: `lib/Basic/Diagnostic.cpp:921` and `:929`, arguments
of disabled assertions. The 412-unit report used the option for `isDigit` too, also for two calls in disabled assertions. With `-UNDEBUG` the
unit passes GCC 13's syntax check.
