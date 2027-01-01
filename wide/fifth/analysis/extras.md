## Conflicts, each named

| Readers | Order | Class / kind | Text | Place | Entities |
|---|---|---|---|---|---|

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

distinct readers: 147

| Readers | Reason | One reader |
|---|---|---|
| 146 | finding: Changed | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 132 | finding: Removed | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 132 | finding: Added | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 130 | finding: DerivedIndeterminate | `src/clang/lib/Tooling/AllTUsExecution.cpp` |
| 90 | finding: DerivedChanged | `src/clang/lib/Tooling/AllTUsExecution.cpp` |

## The 15 most frequent first errors

images not parsed 742, of them with a named first error 742, different texts 4

| Images | First error | Most frequent place (near, not exact) | One reader |
|---|---|---|---|
| 624 | expected namespace name | `src/clang/lib/AST/ExprConstShared.h:24` (5) | `src/clang/lib/Frontend/DependencyFile.cpp` |
| 116 | no member named 'clang' in the global namespace | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:409` (116) | `src/clang/unittests/Analysis/FlowSensitive/TransferBranchTest.cpp` |
| 1 | use of undeclared identifier 'clang' | `src/clang/unittests/Driver/MultilibTest.cpp:23` (1) | `src/clang/unittests/Driver/MultilibTest.cpp` |
| 1 | reference to 'Diagnostic' is ambiguous | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:46` (1) | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp` |
