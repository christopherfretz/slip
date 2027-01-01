## Conflicts, each named

| Readers | Order | Class / kind | Text | Place | Entities |
|---|---|---|---|---|---|
| 1 | 1 | collision/declaration / digest_unknown | the outcome digest is unknown: source: the front end refuses the move of the plan: DestinationCollision OneEntity(ClassOrEnum): `clang::SourceMgr` and `llvm::SourceMgr`, at src/clang/include/clang/AST/CommentSema.h:26 and src/llvm/include/llvm/Support/SourceMgr.h:31 | `src/clang/include/clang/AST/CommentSema.h:26` | clang::SourceMgr, llvm::SourceMgr |
| 0 | 1 | collision/declaration / ownership_merge | ownership_merge | `src/clang/include/clang/Analysis/Analyses/Dominators.h:38` | clang::DomTreeNode, llvm::DomTreeNode |

conflicts that name a renamed name: 0

## The four openings

- `AST/ASTFwd.h:17`: not among the unwritten openings of the last plan; pins it gave in any plan round: none
- `AST/Type.h:111`: not among the unwritten openings of the last plan; pins it gave in any plan round: none
- `UncheckedOptionalAccessModel.cpp:38`: not among the unwritten openings of the last plan; pins it gave in any plan round: none
- `FlowSensitive/SolverTest.h:17`: NOT written, `stay_not_honoured`, 1 movers (`clang::dataflow::test::SolverTest`); pins it gave in any plan round: {'stay_not_honoured': 1}
- other openings not written: 0

## `place_read_two_ways`

557 items, by file: {'build/tools/clang/include/clang/AST/StmtNodes.inc': 509, 'build/tools/clang/include/clang/AST/StmtDataCollectors.inc': 30, 'src/clang/include/clang/Basic/NodeNames.h': 8, 'src/clang/lib/Analysis/CloneDetection.cpp': 6, 'src/clang/lib/CodeGen/CodeGenPGO.cpp': 3, 'src/clang/unittests/Analysis/FlowSensitive/WatchedLiteralsSolverTest.cpp': 1}

```json
{
 "id": "60f0d9e346f133f1",
 "class": "spelling",
 "kind": "place_read_two_ways",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 6,
  "first": [
   "src/clang/lib/AST/ASTStructuralEquivalence.cpp",
   "src/clang/lib/AST/Stmt.cpp",
   "src/clang/lib/AST/StmtPrinter.cpp",
   "src/clang/lib/AST/StmtProfile.cpp",
   "src/clang/lib/Analysis/CloneDetection.cpp"
  ],
  "witness": "src/clang/lib/Analysis/CloneDetection.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 19,
  "column": 40
 },
 "read_by": 529,
 "texts": [
  {
   "entity": "clang::StringLiteral_clang",
   "text": "StringLiteral_clang",
   "edit": false,
   "readers": 284
  },
  {
   "entity": "clang::StringLiteral_clang",
   "text": "::llvm::StringLiteral_clang",
   "edit": false,
   "readers": 323
  },
  {
   "entity": "clang::StringLiteral_clang",
   "text": "::llvm::StringLiteral_clang",
   "edit": true,
   "readers": 6
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::StringLiteral_clang needs `::llvm::StringLiteral_clang`; clang::StringLiteral_clang needs `StringLiteral_clang`",
 "entities": [
  {
   "name": "clang::StringLiteral_clang",
   "kind": "class",
   "key": "c692b839032058ea375d5630f4812829a02c5c33ef7f5f241f141a4a0aa12023",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "30957833263b940f0a28b163934842674efcab1415a8987ee7fdc69a667ebfca",
 "tried": [
  {
   "spelling": "StringLiteral_clang",
   "refuted_by": [
    "sema_undeclared_var_use",
    "sema_unknown_typename"
   ],
   "readers": {
    "count": 6,
    "first": [
     "src/clang/lib/AST/ASTStructuralEquivalence.cpp",
     "src/clang/lib/AST/Stmt.cpp",
     "src/clang/lib/AST/StmtPrinter.cpp",
     "src/clang/lib/AST/StmtProfile.cpp",
     "src/clang/lib/Analysis/CloneDetection.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::StringLiteral_clang",
   "command": null,
   "effect": "clang::StringLiteral_clang does not move",
   "workaround": true
  }
 ]
}
```

## Readers refused, the image parses

distinct readers: 82

| Readers | Reason | One reader |
|---|---|---|
| 80 | finding: Changed | `src/clang/lib/ExtractAPI/DeclarationFragments.cpp` |
| 72 | finding: Removed | `src/clang/lib/ExtractAPI/DeclarationFragments.cpp` |
| 71 | finding: Added | `src/clang/lib/ExtractAPI/DeclarationFragments.cpp` |
| 44 | finding: DerivedIndeterminate | `src/clang/tools/libclang/Rewrite.cpp` |
| 24 | finding: DerivedChanged | `src/clang/lib/ExtractAPI/DeclarationFragments.cpp` |
| 1 | ownership_merge: merge | `None` |

## The 15 most frequent first errors

images not parsed 1054, of them with a named first error 1054, different texts 8

| Images | First error | Most frequent place (near, not exact) | One reader |
|---|---|---|---|
| 522 | expected namespace name | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` (132) | `src/clang/unittests/Tooling/Syntax/BuildTreeTest.cpp` |
| 222 | no member named 'clang' in the global namespace | `src/clang/include/clang/AST/RecursiveASTVisitor.h:631` (118) | `src/clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp` |
| 134 | expected identifier | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:75` (134) | `src/clang/lib/StaticAnalyzer/Checkers/ReturnPointerRangeChecker.cpp` |
| 93 | use of undeclared identifier 'clang' | `src/clang/include/clang/Sema/SemaConcept.h:277` (92) | `src/clang/lib/Parse/ParseDecl.cpp` |
| 78 | invalid operands to binary expression ('uint64_t' (aka 'unsigned long') and 'CharUnits') | `src/clang/lib/CodeGen/CGBuilder.h:251` (78) | `src/clang/lib/CodeGen/CGHLSLRuntime.cpp` |
| 3 | out-of-line declaration of 'createHTMLDiagnosticConsumer' does not match any declaration in namespace 'llvm::ento' | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:31` (3) | `src/clang/lib/StaticAnalyzer/Core/HTMLDiagnostics.cpp` |
| 1 | no matching function for call to 'abs' | `src/clang/lib/AST/CommentSema.cpp:1018` (1) | `src/clang/lib/AST/CommentSema.cpp` |
| 1 | reference to 'MacroDefinitionRecord' is ambiguous | `src/clang/lib/ExtractAPI/API.cpp:148` (1) | `src/clang/lib/ExtractAPI/API.cpp` |
