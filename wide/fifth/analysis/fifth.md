## 1. Images by first error

| First error | Fourth pass | This pass |
|---|---|---|
| `expected namespace name` | 522 | 624 |
| `use of undeclared identifier 'clang'` | 93 | 1 |
| `no member named 'clang' in the global namespace` | 222 | 116 |
| `expected identifier` | 134 | 0 |
| `nested name specifier in a declaration` | 3 | 0 |
| any other | - | 1 |
| images not parsed | 1,054 | 742 |

## 2. Using-directives of owned files that name `clang`

owned files 2407, files in the image's overlay 2207

| The directive names | Retargeted | Kept |
|---|---|---|
| `clang` itself | 268 | 663 |
| a namespace in `clang` | 335 | 6 |

files where the image writes one that the source has not: `src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountChecker.cpp`, `src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountDiagnostics.cpp`

files that keep `using namespace clang;`: 663, of them with no edit at all 3
- `build/tools/clang/lib/Sema/OpenCLBuiltins.inc`: 1
- `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`: 1
- `src/clang/examples/Attribute/Attribute.cpp`: 1
- `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`: 1
- `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`: 1
- `src/clang/examples/PluginsOrder/PluginsOrder.cpp`: 1
- `src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp`: 1
- `src/clang/include/clang/Analysis/RetainSummaryManager.h`: 1
- `src/clang/lib/APINotes/APINotesManager.cpp`: 1
- `src/clang/lib/APINotes/APINotesYAMLCompiler.cpp`: 1
- `src/clang/lib/ARCMigrate/ARCMT.cpp`: 1
- `src/clang/lib/ARCMigrate/PlistReporter.cpp`: 1
- `src/clang/lib/ARCMigrate/TransAPIUses.cpp`: 1
- `src/clang/lib/ARCMigrate/TransARCAssign.cpp`: 1
- `src/clang/lib/ARCMigrate/TransAutoreleasePool.cpp`: 1
- `src/clang/lib/ARCMigrate/TransBlockObjCVariable.cpp`: 1
- `src/clang/lib/ARCMigrate/TransGCAttrs.cpp`: 1
- `src/clang/lib/ARCMigrate/TransGCCalls.cpp`: 1
- `src/clang/lib/ARCMigrate/TransProperties.cpp`: 1
- `src/clang/lib/ARCMigrate/TransProtectedScope.cpp`: 1
- `src/clang/lib/ARCMigrate/TransRetainReleaseDealloc.cpp`: 1
- `src/clang/lib/ARCMigrate/TransUnbridgedCasts.cpp`: 1
- `src/clang/lib/ARCMigrate/TransZeroOutPropsInDealloc.cpp`: 1
- `src/clang/lib/ARCMigrate/TransformActions.cpp`: 1
- `src/clang/lib/ARCMigrate/Transforms.cpp`: 1
- `src/clang/lib/AST/APValue.cpp`: 1
- `src/clang/lib/AST/ASTConcept.cpp`: 1
- `src/clang/lib/AST/ASTContext.cpp`: 1
- `src/clang/lib/AST/ASTDiagnostic.cpp`: 1
- `src/clang/lib/AST/ASTImporter.cpp`: 1
- `src/clang/lib/AST/ASTStructuralEquivalence.cpp`: 1
- `src/clang/lib/AST/ASTTypeTraits.cpp`: 1
- `src/clang/lib/AST/AttrImpl.cpp`: 1
- `src/clang/lib/AST/CXXInheritance.cpp`: 1
- `src/clang/lib/AST/ComparisonCategories.cpp`: 1
- `src/clang/lib/AST/ComputeDependence.cpp`: 1
- `src/clang/lib/AST/Decl.cpp`: 1
- `src/clang/lib/AST/DeclBase.cpp`: 1
- `src/clang/lib/AST/DeclCXX.cpp`: 1
- `src/clang/lib/AST/DeclObjC.cpp`: 1
- `src/clang/lib/AST/DeclPrinter.cpp`: 1
- `src/clang/lib/AST/DeclTemplate.cpp`: 1
- `src/clang/lib/AST/DeclarationName.cpp`: 1
- `src/clang/lib/AST/Expr.cpp`: 1
- `src/clang/lib/AST/ExprCXX.cpp`: 1
- `src/clang/lib/AST/ExprClassification.cpp`: 1
- `src/clang/lib/AST/ExprConcepts.cpp`: 1
- `src/clang/lib/AST/ExprConstShared.h`: 1
- `src/clang/lib/AST/ExprObjC.cpp`: 1
- `src/clang/lib/AST/ExternalASTMerger.cpp`: 1
- `src/clang/lib/AST/InheritViz.cpp`: 1
- `src/clang/lib/AST/Interp/InterpFrame.cpp`: 1
- `src/clang/lib/AST/ItaniumCXXABI.cpp`: 1
- `src/clang/lib/AST/ItaniumMangle.cpp`: 1
- `src/clang/lib/AST/JSONNodeDumper.cpp`: 1
- `src/clang/lib/AST/Mangle.cpp`: 1
- `src/clang/lib/AST/MicrosoftCXXABI.cpp`: 1
- `src/clang/lib/AST/MicrosoftMangle.cpp`: 1
- `src/clang/lib/AST/NSAPI.cpp`: 1
- `src/clang/lib/AST/ODRDiagsEmitter.cpp`: 1

## 3. `place_read_two_ways`

557 items, by file:
- `build/tools/clang/include/clang/AST/StmtNodes.inc`: 509
- `build/tools/clang/include/clang/AST/StmtDataCollectors.inc`: 30
- `src/clang/include/clang/Basic/NodeNames.h`: 8
- `src/clang/lib/Analysis/CloneDetection.cpp`: 6
- `src/clang/lib/CodeGen/CodeGenPGO.cpp`: 3
- `src/clang/unittests/Analysis/FlowSensitive/WatchedLiteralsSolverTest.cpp`: 1

## 4. Readers by records and digest

- `digest_table`: `{"accepted": {"equal": 24, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 329, "equal_in_core": 0, "different": 0, "unknown": 0}, "refused": {"equal": 147, "equal_in_core": 0, "different": 0, "unknown": 742}}`
- `digest_rows_not_live_unequal`: `{"readers": 395, "different": 0, "added": 13503, "removed": 0}`
- `map_refusals`: `[]`
- `digest_unknown_reasons`: `[{"reason": "image: UnitHasErrors", "rows": 0, "readers": 742}]`
- `accepted_by_records_digest_different`: `{"readers": 0, "first": null}`

## 5. The movement states of the readers, first round

plan `a3108433450e`: 1242 shards, 1242 with a state

| State | Readers |
|---|---|
| `whole_renamed` | 1045 |
| `has_movement` | 183 |
| `nothing_moves` | 14 |

## 6. The three places of a kept qualified name

### `SemaConcept.h:277`

images that fail first here: 0
the source: `return clang::subsumes(PDNF, QCNF, E);`
the image: `bool subsumes(const NormalForm &PDNF, const NormalForm &QCNF,`; `Subsumes = subsumes(PDNF, QCNF, E);`; `return ::llvm::subsumes(PDNF, QCNF, E);`

```json
{
 "path": "src/clang/include/clang/Sema/SemaConcept.h",
 "lo": 10371,
 "hi": 10386,
 "slot": null,
 "classes": [
  "spell_rejected"
 ],
 "candidates": 1,
 "rung": 1,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

### `RecursiveASTVisitor.h:631`

images that fail first here: 0
the source: `if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`
the image: `if (::llvm::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`; `if (::llvm::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`

```json
{
 "path": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
 "lo": 28412,
 "hi": 28441,
 "slot": null,
 "classes": [
  "proposed"
 ],
 "candidates": 1,
 "rung": 1,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

```json
{
 "path": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
 "lo": 28443,
 "hi": 28462,
 "slot": null,
 "classes": [
  "unedited"
 ],
 "candidates": 0,
 "rung": 0,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

### `ASTMatchersMacros.h:234`

images that fail first here: 0
the source: `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \`
the image: `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::llvm::ast_matchers::internal::MatcherInterface<No

```json
{
 "path": "src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h",
 "lo": 13817,
 "hi": 13866,
 "slot": null,
 "classes": [
  "spell_rejected"
 ],
 "candidates": 1,
 "rung": 1,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

