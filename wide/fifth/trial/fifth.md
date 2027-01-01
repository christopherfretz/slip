## 1. Images by first error

| First error | Fourth pass | This pass |
|---|---|---|
| `expected namespace name` | 522 | 0 |
| `use of undeclared identifier 'clang'` | 93 | 0 |
| `no member named 'clang' in the global namespace` | 222 | 0 |
| `expected identifier` | 134 | 0 |
| `nested name specifier in a declaration` | 3 | 0 |
| any other | - | 31 |
| images not parsed | 1,054 | 31 |

## 2. Using-directives of owned files that name `clang`

owned files 189, files in the image's overlay 399

| The directive names | Retargeted | Kept |
|---|---|---|
| `clang` itself | 0 | 0 |
| a namespace in `clang` | 0 | 0 |

files that keep `using namespace clang;`: 0, of them with no edit at all 0

## 3. `place_read_two_ways`

678 items, by file:
- `build/tools/clang/include/clang/AST/StmtNodes.inc`: 509
- `build/tools/clang/include/clang/AST/DeclNodes.inc`: 97
- `src/clang/include/clang/AST/StmtVisitor.h`: 51
- `build/tools/clang/include/clang/AST/TypeNodes.inc`: 12
- `src/clang/include/clang/Basic/NodeNames.h`: 8
- `src/clang/include/clang/AST/ASTTypeTraits.h`: 1

## 4. Readers by records and digest

- `digest_table`: `{"accepted": {"equal": 2, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 1, "equal_in_core": 0, "different": 0, "unknown": 0}, "refused": {"equal": 0, "equal_in_core": 0, "different": 0, "unknown": 31}}`
- `digest_rows_not_live_unequal`: `{"readers": 0, "different": 0, "added": 0, "removed": 0}`
- `map_refusals`: `[]`
- `digest_unknown_reasons`: `[{"reason": "image: UnitHasErrors", "rows": 0, "readers": 31}]`
- `accepted_by_records_digest_different`: `{"readers": 0, "first": null}`

## 5. The movement states of the readers, first round

plan `96bd18686798`: 34 shards, 34 with a state

| State | Readers |
|---|---|
| `two_sides` | 30 |
| `has_movement` | 3 |
| `whole_renamed` | 1 |
- `src/clang/lib/StaticAnalyzer/Core/BlockCounter.cpp`: has_movement
- `src/clang/lib/CodeGen/CGCUDARuntime.cpp`: two_sides
- `src/clang/lib/Sema/SemaConcept.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/ConstraintManager.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/CheckerHelpers.cpp`: two_sides
- `src/clang/lib/Sema/SemaAVR.cpp`: two_sides
- `src/clang/lib/CodeGen/CGDecl.cpp`: two_sides
- `src/clang/lib/Sema/SemaConsumer.cpp`: has_movement
- `src/clang/lib/StaticAnalyzer/Core/SymbolManager.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/Environment.cpp`: two_sides
- `src/clang/lib/CodeGen/CGExprScalar.cpp`: two_sides
- `src/clang/lib/CodeGen/ModuleBuilder.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/SarifDiagnostics.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/APSIntType.cpp`: whole_renamed
- `src/clang/lib/Frontend/CompilerInvocation.cpp`: two_sides
- `src/clang/lib/Sema/SemaTemplateDeduction.cpp`: two_sides
- `src/clang/lib/CodeGen/CGVTT.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Frontend/AnalysisConsumer.cpp`: two_sides
- `src/clang/lib/CodeGen/CGExpr.cpp`: two_sides
- `src/clang/lib/CodeGen/CGObjCRuntime.cpp`: two_sides
- `src/clang/lib/AST/CommentSema.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/ExprEngineCXX.cpp`: two_sides
- `src/clang/lib/Analysis/Dominators.cpp`: two_sides
- `src/clang/lib/Format/FormatToken.cpp`: has_movement
- `src/clang/lib/StaticAnalyzer/Core/PlistDiagnostics.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/CallDescription.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/HTMLDiagnostics.cpp`: two_sides
- `src/clang/lib/CodeGen/ABIInfo.cpp`: two_sides
- `src/clang/lib/Sema/SemaTemplateInstantiate.cpp`: two_sides
- `src/clang/lib/StaticAnalyzer/Core/RegionStore.cpp`: two_sides
- `src/clang/lib/Interpreter/Value.cpp`: two_sides
- `src/clang/lib/CodeGen/Targets/ARC.cpp`: two_sides
- `src/clang/lib/CodeGen/CodeGenTBAA.cpp`: two_sides
- `src/clang/lib/CodeGen/Targets/M68k.cpp`: two_sides

## 6. The three places of a kept qualified name

### `SemaConcept.h:277`

images that fail first here: 0
the source: `return clang::subsumes(PDNF, QCNF, E);`
the image: `bool subsumes(const NormalForm &PDNF, const NormalForm &QCNF,`; `Subsumes = subsumes(PDNF, QCNF, E);`; `return llvm::subsumes(PDNF, QCNF, E);`

```json
{
 "path": "src/clang/include/clang/Sema/SemaConcept.h",
 "lo": 10371,
 "hi": 10386,
 "slot": null,
 "classes": [
  "spell_rejected"
 ],
 "candidates": 2,
 "rung": 1,
 "comparison": "blinded",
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
the image: `: public ::clang::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::clang::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::clang::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \`; `: public ::clang::ast_matchers::internal::MatcherInterface<Type> {       \`; `: public ::clang::ast_matchers::internal::MatcherInte

```json
{
 "path": "src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h",
 "lo": 13817,
 "hi": 13866,
 "slot": null,
 "classes": [
  "spell_rejected"
 ],
 "candidates": 0,
 "rung": 0,
 "comparison": "reader",
 "base_readers": [],
 "refutations": []
}
```

