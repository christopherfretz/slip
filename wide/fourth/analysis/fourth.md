judgment file `site-ladders-9223372036854775808.json`; images not parsed 1054, with a first error 1054; list `conflicts.json`, 7678 items

## 1. W1: a qualified name in a macro argument


forward declaration with a nested name: 0 images by first error

a paste that makes no token: 0 images by first error

`place_read_two_ways`: 557 items, roots 557, by file {'build/tools/clang/include/clang/AST/StmtNodes.inc': 509, 'build/tools/clang/include/clang/AST/StmtDataCollectors.inc': 30, 'src/clang/include/clang/Basic/NodeNames.h': 8, 'src/clang/lib/Analysis/CloneDetection.cpp': 6, 'src/clang/lib/CodeGen/CodeGenPGO.cpp': 3, 'src/clang/unittests/Analysis/FlowSensitive/WatchedLiteralsSolverTest.cpp': 1}

- 6 readers, `src/clang/include/clang/Basic/NodeNames.h:19`: `#define CLANG_NODE_IS_StringLiteral ~, StringLiteral_clang`; one place of a macro is read as entities that need different text, so it keeps its own: clang::StringLiteral_clang needs `::llvm::StringLiteral_clang`; clang::StringLiteral_clang needs `StringLiteral_clang`
- 6 readers, `src/clang/include/clang/Basic/NodeNames.h:21`: `#define CLANG_NODE_IS_BinaryOperator ~, BinaryOperator_clang`; one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryOperator_clang needs `::llvm::BinaryOperator_clang`; clang::BinaryOperator_clang needs `BinaryOperator_clang`
- 6 readers, `src/clang/include/clang/Basic/NodeNames.h:22`: `#define CLANG_NODE_IS_UnaryOperator ~, UnaryOperator_clang`; one place of a macro is read as entities that need different text, so it keeps its own: clang::UnaryOperator_clang needs `::llvm::UnaryOperator_clang`; clang::UnaryOperator_clang needs `UnaryOperator_clang`
- 6 readers, `src/clang/include/clang/Basic/NodeNames.h:25`: `#define CLANG_NODE_IS_PointerType ~, PointerType_clang`; one place of a macro is read as entities that need different text, so it keeps its own: clang::PointerType_clang needs `::llvm::PointerType_clang`; clang::PointerType_clang needs `PointerType_clang`
- 6 readers, `src/clang/include/clang/Basic/NodeNames.h:26`: `#define CLANG_NODE_IS_VectorType ~, VectorType_clang`; one place of a macro is read as entities that need different text, so it keeps its own: clang::VectorType_clang needs `::llvm::VectorType_clang`; clang::VectorType_clang needs `VectorType_clang`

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

## 2. W2: a directive or qualifier that names `clang`


expected namespace name: 522 images by first error
- 132 images, `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126`: expected namespace name
  - the source: `using namespace clang;`
  - the image, line 126: `using namespace clang;`
  - one reader: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`
- 5 images, `src/clang/lib/AST/ExprConstShared.h:24`: expected namespace name
  - the source: `using namespace clang;`
  - the image, line 24: `using namespace clang;`
  - one reader: `src/clang/lib/AST/ExprConstant.cpp`
- 3 images, `src/clang/include/clang/Analysis/RetainSummaryManager.h:30`: expected namespace name
  - the source: `using namespace clang;`
  - the image, line 30: `using namespace clang;`
  - one reader: `src/clang/lib/Analysis/RetainSummaryManager.cpp`

undeclared identifier 'clang': 93 images by first error
- 92 images, `src/clang/include/clang/Sema/SemaConcept.h:277`: use of undeclared identifier 'clang'
  - the source: `return clang::subsumes(PDNF, QCNF, E);`
  - the image, line 277: `return clang::subsumes(PDNF, QCNF, E);`
  - one reader: `src/clang/examples/Attribute/Attribute.cpp`
- 1 images, `src/clang/unittests/Driver/MultilibTest.cpp:23`: use of undeclared identifier 'clang'
  - the source: `using namespace clang::driver;`
  - the image, line 23: `using namespace clang::driver;`
  - one reader: `src/clang/unittests/Driver/MultilibTest.cpp`

any other first error that names 'clang' alone: 222 images by first error
- 118 images, `src/clang/include/clang/AST/RecursiveASTVisitor.h:631`: no member named 'clang' in the global namespace
  - the source: `if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`
  - the image, line 631: `if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \`
  - one reader: `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`
- 104 images, `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:234`: no member named 'clang' in the global namespace
  - the source: `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \`
  - the image, line 234: `: public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \`
  - one reader: `src/clang/lib/ASTMatchers/ASTMatchFinder.cpp`

## 3. W3: the judgment over time

judgment from minute 76.4 to 88.6, 73 samples

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 23.2 | 31 | 1.2 | 18.7 |
| 2 to 4 | 23.2 | 25 | 2.0 | 19.1 |
| 4 to 6 | 25.3 | 29 | 1.9 | 20.8 |
| 6 to 8 | 24.8 | 27 | 1.5 | 18.4 |
| 8 to 10 | 24.3 | 28 | 1.6 | 19.8 |
| 10 to 12 | 24.1 | 29 | 1.4 | 20.6 |
| 12 to 14 | 1.0 | 1 | 1.0 | 10.4 |

workers mean 23.8, most 31; largest worker (its own high-water mark) 2.0 GiB; all processes 20.8 GiB
peak of one worker by the log: least 0.1, middle 0.5, most 2.0 GiB (1242 jobs)

## 4. W4: the list of the judgment beside the final list

| | judgment 1 | final |
|---|---|---|
| items | 7678 | 7678 |
| roots | 1357 | 1357 |
| conflicts | 2 | 2 |
| gaps | 7676 | 7676 |
| classes | `{"spelling": 7264, "collision/declaration": 2, "collision/binding": 0, "proof": 412, "unattributed": 0}` | `{"spelling": 7264, "collision/declaration": 2, "collision/binding": 0, "proof": 412, "unattributed": 0}` |
| readers | `{"total": 1242, "accepted": 165, "not_parsed": 1054, "refused": 23, "no_verdict": 0}` | `{"total": 1242, "accepted": 165, "not_parsed": 1054, "refused": 23, "no_verdict": 0}` |

ids only in the judgment's list 0, only in the final one 0
- `conflicts.judgment-1.json`: 17924163 bytes
- `conflicts.judgment-1.txt`: 3825819 bytes
- `conflicts.json`: 17924225 bytes
- `conflicts.txt`: 3825873 bytes

## 5. The renamed names in the list

- `StringLiteral` (ten): in the text of 3 items, subject of 3, conflicts 0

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

- `Type` (ten): in the text of 0 items, subject of 4, conflicts 0
- `ArrayType` (ten): in the text of 3 items, subject of 3, conflicts 0

```json
{
 "id": "e84f0bcf4378195a",
 "class": "spelling",
 "kind": "place_read_two_ways",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 2,
  "first": [
   "src/clang/lib/AST/Type.cpp",
   "src/clang/lib/Sema/SemaTemplate.cpp"
  ],
  "witness": "src/clang/lib/AST/Type.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 23,
  "column": 36
 },
 "read_by": 838,
 "texts": [
  {
   "entity": "clang::ArrayType_clang",
   "text": "ArrayType_clang",
   "edit": false,
   "readers": 838
  },
  {
   "entity": "clang::ArrayType_clang",
   "text": "::llvm::ArrayType_clang",
   "edit": false,
   "readers": 274
  },
  {
   "entity": "clang::ArrayType_clang",
   "text": "::llvm::ArrayType_clang",
   "edit": true,
   "readers": 2
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayType_clang needs `::llvm::ArrayType_clang`; clang::ArrayType_clang needs `ArrayType_clang`",
 "entities": [
  {
   "name": "clang::ArrayType_clang",
   "kind": "class",
   "key": "99c1e088bd11ffcf64b3ba3604f77ebd320526f34f8792cdce9e96de269a6d6e",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "a21b1bfbcd3af50615a9bff1ec2e2b460a94b312e5860436ef223818aed7854f",
 "tried": [
  {
   "spelling": "ArrayType_clang",
   "refuted_by": [
    "sema_undeclared_var_use",
    "sema_unknown_typename"
   ],
   "readers": {
    "count": 2,
    "first": [
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/Sema/SemaTemplate.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::ArrayType_clang",
   "command": null,
   "effect": "clang::ArrayType_clang does not move",
   "workaround": true
  }
 ]
}
```

- `FunctionType` (ten): in the text of 3 items, subject of 3, conflicts 0

```json
{
 "id": "0a6a9c4d39bd1cbe",
 "class": "spelling",
 "kind": "place_read_two_ways",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 2,
  "first": [
   "src/clang/lib/AST/Type.cpp",
   "src/clang/lib/Sema/SemaTemplate.cpp"
  ],
  "witness": "src/clang/lib/AST/Type.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 24,
  "column": 39
 },
 "read_by": 838,
 "texts": [
  {
   "entity": "clang::FunctionType_clang",
   "text": "FunctionType_clang",
   "edit": false,
   "readers": 838
  },
  {
   "entity": "clang::FunctionType_clang",
   "text": "::llvm::FunctionType_clang",
   "edit": false,
   "readers": 274
  },
  {
   "entity": "clang::FunctionType_clang",
   "text": "::llvm::FunctionType_clang",
   "edit": true,
   "readers": 2
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::FunctionType_clang needs `::llvm::FunctionType_clang`; clang::FunctionType_clang needs `FunctionType_clang`",
 "entities": [
  {
   "name": "clang::FunctionType_clang",
   "kind": "class",
   "key": "8daedea3feffb10ecbb536554809e61cc16dbbfab045181b4d494b7446bde2a9",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "974d216c32612b632eccd61e4f43b524a35a01cd03467c245c27808408f92a51",
 "tried": [
  {
   "spelling": "FunctionType_clang",
   "refuted_by": [
    "sema_undeclared_var_use",
    "sema_unknown_typename"
   ],
   "readers": {
    "count": 2,
    "first": [
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/Sema/SemaTemplate.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::FunctionType_clang",
   "command": null,
   "effect": "clang::FunctionType_clang does not move",
   "workaround": true
  }
 ]
}
```

- `PointerType` (ten): in the text of 3 items, subject of 3, conflicts 0

```json
{
 "id": "9837b67a83c3cdc1",
 "class": "spelling",
 "kind": "place_read_two_ways",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 6,
  "first": [
   "src/clang/lib/AST/ExprConstant.cpp",
   "src/clang/lib/AST/ItaniumMangle.cpp",
   "src/clang/lib/AST/MicrosoftMangle.cpp",
   "src/clang/lib/AST/Type.cpp",
   "src/clang/lib/AST/TypePrinter.cpp"
  ],
  "witness": "src/clang/lib/AST/ExprConstant.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 25,
  "column": 38
 },
 "read_by": 838,
 "texts": [
  {
   "entity": "clang::PointerType_clang",
   "text": "PointerType_clang",
   "edit": false,
   "readers": 838
  },
  {
   "entity": "clang::PointerType_clang",
   "text": "::llvm::PointerType_clang",
   "edit": false,
   "readers": 275
  },
  {
   "entity": "clang::PointerType_clang",
   "text": "::llvm::PointerType_clang",
   "edit": true,
   "readers": 6
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::PointerType_clang needs `::llvm::PointerType_clang`; clang::PointerType_clang needs `PointerType_clang`",
 "entities": [
  {
   "name": "clang::PointerType_clang",
   "kind": "class",
   "key": "5219d55857f0eaff8783646e61abe95902544ed2a68a705ee79fe6e795c2c023",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "bd300e0e49c3a191e226332fb37b1a8bcdb5d3ea12db5c1da15755044bd25173",
 "tried": [
  {
   "spelling": "PointerType_clang",
   "refuted_by": [
    "sema_undeclared_var_use",
    "sema_unknown_typename"
   ],
   "readers": {
    "count": 6,
    "first": [
     "src/clang/lib/AST/ExprConstant.cpp",
     "src/clang/lib/AST/ItaniumMangle.cpp",
     "src/clang/lib/AST/MicrosoftMangle.cpp",
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/AST/TypePrinter.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::PointerType_clang",
   "command": null,
   "effect": "clang::PointerType_clang does not move",
   "workaround": true
  }
 ]
}
```

- `VectorType` (ten): in the text of 3 items, subject of 3, conflicts 0

```json
{
 "id": "6321cac99961fe8f",
 "class": "spelling",
 "kind": "place_read_two_ways",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 6,
  "first": [
   "src/clang/lib/AST/ExprConstant.cpp",
   "src/clang/lib/AST/ItaniumMangle.cpp",
   "src/clang/lib/AST/MicrosoftMangle.cpp",
   "src/clang/lib/AST/Type.cpp",
   "src/clang/lib/AST/TypePrinter.cpp"
  ],
  "witness": "src/clang/lib/AST/ExprConstant.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 26,
  "column": 37
 },
 "read_by": 838,
 "texts": [
  {
   "entity": "clang::VectorType_clang",
   "text": "VectorType_clang",
   "edit": false,
   "readers": 838
  },
  {
   "entity": "clang::VectorType_clang",
   "text": "::llvm::VectorType_clang",
   "edit": false,
   "readers": 275
  },
  {
   "entity": "clang::VectorType_clang",
   "text": "::llvm::VectorType_clang",
   "edit": true,
   "readers": 6
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::VectorType_clang needs `::llvm::VectorType_clang`; clang::VectorType_clang needs `VectorType_clang`",
 "entities": [
  {
   "name": "clang::VectorType_clang",
   "kind": "class",
   "key": "14285fbde9445ccc888ff71613f27a643d847747b41b308399ab42df5fef35a5",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "d762ead4b8139b45abf749cdab252abcfcd2c6029118f9555a528fa163d2e446",
 "tried": [
  {
   "spelling": "VectorType_clang",
   "refuted_by": [
    "sema_undeclared_var_use",
    "sema_unknown_typename"
   ],
   "readers": {
    "count": 6,
    "first": [
     "src/clang/lib/AST/ExprConstant.cpp",
     "src/clang/lib/AST/ItaniumMangle.cpp",
     "src/clang/lib/AST/MicrosoftMangle.cpp",
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/AST/TypePrinter.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::VectorType_clang",
   "command": null,
   "effect": "clang::VectorType_clang does not move",
   "workaround": true
  }
 ]
}
```

- `BinaryOperator` (ten): in the text of 4 items, subject of 4, conflicts 0

```json
{
 "id": "9f8082d91504892a",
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
  "line": 21,
  "column": 41
 },
 "read_by": 512,
 "texts": [
  {
   "entity": "clang::BinaryOperator_clang",
   "text": "BinaryOperator_clang",
   "edit": false,
   "readers": 255
  },
  {
   "entity": "clang::BinaryOperator_clang",
   "text": "::llvm::BinaryOperator_clang",
   "edit": false,
   "readers": 323
  },
  {
   "entity": "clang::BinaryOperator_clang",
   "text": "::llvm::BinaryOperator_clang",
   "edit": true,
   "readers": 6
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryOperator_clang needs `::llvm::BinaryOperator_clang`; clang::BinaryOperator_clang needs `BinaryOperator_clang`",
 "entities": [
  {
   "name": "clang::BinaryOperator_clang",
   "kind": "class",
   "key": "dcfb9f23e2da01e3fae39e06ddfb13231ab62cb70e91af32a29410ff449aec77",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "8e46b03decd67952118c51504d32932e794df9deb13b45a5698d91c8b9c5225b",
 "tried": [
  {
   "spelling": "BinaryOperator_clang",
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
   "line": "stay clang::BinaryOperator_clang",
   "command": null,
   "effect": "clang::BinaryOperator_clang does not move",
   "workaround": true
  }
 ]
}
```

- `UnaryOperator` (ten): in the text of 3 items, subject of 3, conflicts 0

```json
{
 "id": "baab6700b99fa220",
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
  "line": 22,
  "column": 40
 },
 "read_by": 512,
 "texts": [
  {
   "entity": "clang::UnaryOperator_clang",
   "text": "UnaryOperator_clang",
   "edit": false,
   "readers": 255
  },
  {
   "entity": "clang::UnaryOperator_clang",
   "text": "::llvm::UnaryOperator_clang",
   "edit": false,
   "readers": 323
  },
  {
   "entity": "clang::UnaryOperator_clang",
   "text": "::llvm::UnaryOperator_clang",
   "edit": true,
   "readers": 6
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::UnaryOperator_clang needs `::llvm::UnaryOperator_clang`; clang::UnaryOperator_clang needs `UnaryOperator_clang`",
 "entities": [
  {
   "name": "clang::UnaryOperator_clang",
   "kind": "class",
   "key": "1e8be349a8d9abddd3049a912f40f45a1f534f99a5f2c006f39e18336d09f80a",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "713cd1dbeb8169e5f584bf73d405e3a8155a1b9d34d52d0151e3cf4a5a6434a9",
 "tried": [
  {
   "spelling": "UnaryOperator_clang",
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
   "line": "stay clang::UnaryOperator_clang",
   "command": null,
   "effect": "clang::UnaryOperator_clang does not move",
   "workaround": true
  }
 ]
}
```

- `ConstantExpr` (ten): in the text of 3 items, subject of 3, conflicts 0

```json
{
 "id": "c77b085ae40daebc",
 "class": "spelling",
 "kind": "place_read_two_ways",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 4,
  "first": [
   "src/clang/lib/AST/ASTStructuralEquivalence.cpp",
   "src/clang/lib/AST/Stmt.cpp",
   "src/clang/lib/AST/StmtPrinter.cpp",
   "src/clang/lib/AST/StmtProfile.cpp"
  ],
  "witness": "src/clang/lib/AST/StmtPrinter.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 20,
  "column": 39
 },
 "read_by": 511,
 "texts": [
  {
   "entity": "clang::ConstantExpr_clang",
   "text": "ConstantExpr_clang",
   "edit": false,
   "readers": 254
  },
  {
   "entity": "clang::ConstantExpr_clang",
   "text": "::llvm::ConstantExpr_clang",
   "edit": false,
   "readers": 323
  },
  {
   "entity": "clang::ConstantExpr_clang",
   "text": "::llvm::ConstantExpr_clang",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::ConstantExpr_clang needs `::llvm::ConstantExpr_clang`; clang::ConstantExpr_clang needs `ConstantExpr_clang`",
 "entities": [
  {
   "name": "clang::ConstantExpr_clang",
   "kind": "class",
   "key": "6763f546ad6f597a05ca073cb6d21b122f6fbb03d5ae2c1100fea34d44589aa8",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "b16199a000589a02b58aa572aa0c56ab3af6bbf5222b61db065b156a9f979127",
 "tried": [
  {
   "spelling": "ConstantExpr_clang",
   "refuted_by": [
    "sema_undeclared_var_use",
    "sema_unknown_typename"
   ],
   "readers": {
    "count": 4,
    "first": [
     "src/clang/lib/AST/ASTStructuralEquivalence.cpp",
     "src/clang/lib/AST/Stmt.cpp",
     "src/clang/lib/AST/StmtPrinter.cpp",
     "src/clang/lib/AST/StmtProfile.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::ConstantExpr_clang",
   "command": null,
   "effect": "clang::ConstantExpr_clang does not move",
   "workaround": true
  }
 ]
}
```

- `Value` (ten): in the text of 0 items, subject of 0, conflicts 0
- `CallingConv` (eight of the first report): in the text of 0 items, subject of 21, conflicts 0
- `SyncScope` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `format` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `TargetOptions` (eight of the first report): in the text of 0 items, subject of 1, conflicts 0
- `isASCII` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `Module` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `isDigit` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `isHexDigit` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0

`steps.proposed`: 277 lines by first word {'stay': 276, 'rename': 1}; lines with a renamed name 8: `stay clang::StringLiteral_clang`; `stay clang::BinaryOperator_clang`; `stay clang::UnaryOperator_clang`; `stay clang::PointerType_clang`; `stay clang::VectorType_clang`; `stay clang::ConstantExpr_clang`; `stay clang::ArrayType_clang`; `stay clang::FunctionType_clang`

`steps.next`: 293 lines by first word {'rename': 17, 'stay': 276}; lines with a renamed name 24: `rename clang::format format_clang namespace`; `rename clang::TargetOptions TargetOptions_clang class`; `rename clang::isASCII isASCII_clang function`; `rename clang::Module Module_clang class`; `rename clang::isDigit isDigit_clang function`; `rename clang::isHexDigit isHexDigit_clang function`; `rename clang::StringLiteral StringLiteral_clang class`; `rename clang::Type Type_clang class`; `rename clang::ArrayType ArrayType_clang class`; `rename clang::FunctionType FunctionType_clang class`; `rename clang::PointerType PointerType_clang class`; `rename clang::VectorType VectorType_clang class`; `rename clang::BinaryOperator BinaryOperator_clang class`; `rename clang::UnaryOperator UnaryOperator_clang class`; `rename clang::ConstantExpr ConstantExpr_clang class`; `rename clang::Value Value_clang class`; `stay clang::StringLiteral_clang`; `stay clang::BinaryOperator_clang`; `stay clang::UnaryOperator_clang`; `stay clang::PointerType_clang`

## 6. The 25 roots that block most readers

| # | Readers | Later errors | Root | Place |
|---|---|---|---|---|
| 1 | 319 | 313 | spelling / parse_expected: expected identifier | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:70` |
| 2 | 270 | 1379 | spelling / parse_expected_namespace_name: expected namespace name | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` |
| 3 | 167 | 14 | spelling / sema_member_decl_no_match: out-of-line declaration of 'createHTMLDiagnosticConsumer' does not match any declaration in namespace 'llvm::ento' | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:29` |
| 4 | 160 | 307 | spelling / sema_no_member: no member named 'clang' in the global namespace | `src/clang/include/clang/AST/RecursiveASTVisitor.h:631` |
| 5 | 142 | 1367 | spelling / sema_undeclared_var_use: use of undeclared identifier 'clang' | `src/clang/include/clang/Sema/SemaConcept.h:277` |
| 6 | 117 | 266 | spelling / sema_no_member: no member named 'clang' in the global namespace | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:234` |
| 7 | 78 | 139 | spelling / sema_invalid_operands: invalid operands to binary expression ('uint64_t' (aka 'unsigned long') and 'CharUnits') | `src/clang/lib/CodeGen/CGBuilder.h:251` |
| 8 | 22 | 0 | proof / Changed: Changed: llvm::ErrorOr::getStorage() | `src/llvm/include/llvm/Support/ErrorOr.h:237` |
| 9 | 22 | 0 | proof / Changed: Changed: llvm::ErrorOr::getStorage() const | `src/llvm/include/llvm/Support/ErrorOr.h:242` |
| 10 | 22 | 0 | proof / Changed: Changed: llvm::ErrorOr::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const | `src/llvm/include/llvm/Support/ErrorOr.h:233` |
| 11 | 22 | 0 | proof / Changed: Changed: llvm::ErrorOr::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) | `src/llvm/include/llvm/Support/ErrorOr.h:230` |
| 12 | 22 | 0 | proof / Changed: Changed: llvm::MapVector::contains(const type-parameter-0-0 &) const | `src/llvm/include/llvm/ADT/MapVector.h:163` |
| 13 | 22 | 0 | proof / Changed: Changed: llvm::MapVector::erase(const type-parameter-0-0 &) | `src/llvm/include/llvm/ADT/MapVector.h:214` |
| 14 | 22 | 0 | proof / Changed: Changed: llvm::MapVector::erase(typename type-parameter-0-3::iterator) | `src/llvm/include/llvm/ADT/MapVector.h:196` |
| 15 | 22 | 0 | proof / Changed: Changed: llvm::MapVector::find(const type-parameter-0-0 &) | `src/llvm/include/llvm/ADT/MapVector.h:169` |
| 16 | 22 | 0 | proof / Changed: Changed: llvm::MapVector::find(const type-parameter-0-0 &) const | `src/llvm/include/llvm/ADT/MapVector.h:175` |
| 17 | 22 | 0 | proof / Changed: Changed: llvm::MapVector::lookup(const type-parameter-0-0 &) const | `src/llvm/include/llvm/ADT/MapVector.h:114` |
| 18 | 22 | 0 | proof / Changed: Changed: llvm::StringMap::contains(llvm::StringRef) const | `src/llvm/include/llvm/ADT/StringMap.h:273` |
| 19 | 22 | 0 | proof / Changed: Changed: llvm::StringMap::erase(llvm::StringMapIterator<type-parameter-0-0>) | `src/llvm/include/llvm/ADT/StringMap.h:418` |
| 20 | 22 | 0 | proof / Changed: Changed: llvm::StringMap::erase(llvm::StringRef) | `src/llvm/include/llvm/ADT/StringMap.h:424` |
| 21 | 22 | 0 | proof / Changed: Changed: llvm::StringMap::lookup(llvm::StringRef) const | `src/llvm/include/llvm/ADT/StringMap.h:255` |
| 22 | 22 | 0 | proof / Changed: Changed: llvm::StringMap::operator!=(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const | `src/llvm/include/llvm/ADT/StringMap.h:303` |
| 23 | 22 | 0 | proof / Changed: Changed: llvm::StringMap::operator==(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const | `src/llvm/include/llvm/ADT/StringMap.h:285` |
| 24 | 22 | 0 | proof / Changed: Changed: llvm::StringMapIterBase::friend llvm::operator==(const type-parameter-0-0 &, const type-parameter-0-0 &) | `src/llvm/include/llvm/ADT/StringMap.h:454` |
| 25 | 22 | 0 | proof / Changed: Changed: llvm::StringSet::contains(llvm::StringRef) const | `src/llvm/include/llvm/ADT/StringSet.h:55` |

### 1. 319 readers, `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:70`

```json
{
 "id": "be599172bb6ca066",
 "class": "spelling",
 "kind": "parse_expected",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 319,
  "first": [
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ARCMT.cpp",
   "src/clang/lib/ARCMigrate/ARCMTActions.cpp",
   "src/clang/lib/ARCMigrate/ObjCMT.cpp"
  ],
  "witness": "src/clang/unittests/StaticAnalyzer/AnalyzerOptionsTest.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/StaticAnalyzer/Core/Analyses.def",
  "line": 70,
  "column": 5
 },
 "symbol": null,
 "message": "expected identifier",
 "entities": [
  {
   "name": "clang::AnalysisPurgeMode",
   "kind": "enumeration",
   "key": "abe82ab8db4958948d9efe3fd96003a4b7455ea5ba2035242f4f2ffe5aa1ff54",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::AnalyzerOptions",
   "kind": "class",
   "key": "811a24ad196210420f53193bc4f54c4e7be543b5c4c23c97b336dc60d225b6e6",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "1b9ea2940eaf553215d2d8ae6c0a025ff9f0bc6aeeddfe6e8eda9f3af98ff557",
 "tried": [
  {
   "spelling": "::llvm::PurgeStmt",
   "refuted_by": [
    "parse_expected",
    "sema_no_member"
   ],
   "readers": {
    "count": 319,
    "first": [
     "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
     "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
     "src/clang/lib/ARCMigrate/ARCMT.cpp",
     "src/clang/lib/ARCMigrate/ARCMTActions.cpp",
     "src/clang/lib/ARCMigrate/ObjCMT.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::AnalysisPurgeMode",
   "command": null,
   "effect": "clang::AnalysisPurgeMode does not move",
   "workaround": true
  }
 ]
}
```

```cpp
    68  
    69  ANALYSIS_PURGE(
>   70  PurgeStmt, "statement",
    71  "Purge symbols, bindings, and constraints before every statement")
    72  
```

### 2. 270 readers, `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126`

```json
{
 "id": "b0401c866c25801d",
 "class": "spelling",
 "kind": "parse_expected_namespace_name",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 270,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/CodeGen/LinkInModulesPass.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Frontend/CommandLineSourceLoc.h",
  "line": 126,
  "column": 23
 },
 "symbol": null,
 "message": "expected namespace name",
 "entities": [
  {
   "name": "clang::AnalyzerOptions",
   "kind": "class",
   "key": "811a24ad196210420f53193bc4f54c4e7be543b5c4c23c97b336dc60d225b6e6",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::RecursiveASTVisitor",
   "kind": "class_template",
   "key": "955a86cc105bff99306f979d36ac966c868762cc6fa57db0edbb4f682560532b",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::FoldExpandedConstraint",
   "kind": "class",
   "key": "e11e7a0dddb3d5619e6e160f16426bd18fc2ae4cde3bd14cce393925b919fc98",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "9b61f466f99d0e35ec149f0c38c21f94d59c6cc8db959cbdcf28f1633f2b14d7",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (spelling)"
}
```

```cpp
   124  parse(Option &O, StringRef ArgName, StringRef ArgValue,
   125  clang::ParsedSourceLocation &Val) {
>  126  using namespace clang;
   127  
   128  Val = ParsedSourceLocation::FromString(ArgValue);
```

### 3. 167 readers, `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:29`

```json
{
 "id": "cf001aba7f448758",
 "class": "spelling",
 "kind": "sema_member_decl_no_match",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 167,
  "first": [
   "src/clang/lib/Analysis/plugins/CheckerDependencyHandling/CheckerDependencyHandling.cpp",
   "src/clang/lib/Analysis/plugins/CheckerOptionHandling/CheckerOptionHandling.cpp",
   "src/clang/lib/Analysis/plugins/SampleAnalyzer/MainCallChecker.cpp",
   "src/clang/lib/StaticAnalyzer/Checkers/AnalysisOrderChecker.cpp",
   "src/clang/lib/StaticAnalyzer/Checkers/AnalyzerStatsChecker.cpp"
  ],
  "witness": "src/clang/lib/StaticAnalyzer/Core/SarifDiagnostics.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/StaticAnalyzer/Core/Analyses.def",
  "line": 29,
  "column": 22,
  "image": {
   "file": "src/clang/include/clang/StaticAnalyzer/Core/Analyses.def",
   "line": 29,
   "column": 36
  }
 },
 "symbol": null,
 "message": "out-of-line declaration of 'createHTMLDiagnosticConsumer' does not match any declaration in namespace 'llvm::ento'",
 "entities": [
  {
   "name": "clang::ento::createHTMLDiagnosticConsumer(clang::ento::PathDiagnosticConsumerOptions, std::vector<clang::ento::PathDiagnosticConsumer *> &, const std::basic_string<char> &, const clang::Preprocessor &, const clang::cross_tu::CrossTranslationUnitContext &, const clang::MacroExpansionContext &)",
   "kind": "function",
   "key": "6ef1e0593cf955976fe5a19910b03628f4eb25134f46a1d2aad3a68c66a034c1",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "f43bc0b60d7dd6b407cfab7245c9b72f55e1efe9ca6e103fbf0a1ecbb057e5f2",
 "tried": [
  {
   "spelling": "::llvm::ento::createHTMLDiagnosticConsumer",
   "refuted_by": [
    "sema_member_decl_no_match",
    "sema_undeclared_var_use"
   ],
   "readers": {
    "count": 168,
    "first": [
     "src/clang/lib/Analysis/plugins/CheckerDependencyHandling/CheckerDependencyHandling.cpp",
     "src/clang/lib/Analysis/plugins/CheckerOptionHandling/CheckerOptionHandling.cpp",
     "src/clang/lib/Analysis/plugins/SampleAnalyzer/MainCallChecker.cpp",
     "src/clang/lib/Frontend/CompilerInvocation.cpp",
     "src/clang/lib/StaticAnalyzer/Checkers/AnalysisOrderChecker.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::ento::createHTMLDiagnosticConsumer(clang::ento::PathDiagnosticConsumerOptions, std::vector<clang::ento::PathDiagnosticConsumer *> &, const std::basic_string<char> &, const clang::Preprocessor &, const clang::cross_tu::CrossTranslationUnitContext &, const clang::MacroExpansionContext &)",
   "command": null,
   "effect": "clang::ento::createHTMLDiagnosticConsumer(clang::ento::PathDiagnosticConsumerOptions, std::vector<clang::ento::PathDiagnosticConsumer *> &, const std::basic_string<char> &, const clang::Preprocessor &, const clang::cross_tu::CrossTranslationUnitContext &, const clang::MacroExpansionContext &) does not move",
   "workaround": true
  }
 ]
}
```

```cpp
    27  
    28  ANALYSIS_DIAGNOSTICS(HTML, "html", "Output analysis results using HTML",
>   29  createHTMLDiagnosticConsumer)
    30  
    31  ANALYSIS_DIAGNOSTICS(
```

### 4. 160 readers, `src/clang/include/clang/AST/RecursiveASTVisitor.h:631`

```json
{
 "id": "ffb492a5f85d6159",
 "class": "spelling",
 "kind": "sema_no_member",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 160,
  "first": [
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ObjCMT.cpp",
   "src/clang/lib/ARCMigrate/TransAPIUses.cpp"
  ],
  "witness": "src/clang/lib/AST/ASTImporterLookupTable.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
  "line": 631,
  "column": 11
 },
 "uses": 239,
 "used_at": [
  {
   "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
   "line": 24,
   "column": 1
  },
  {
   "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
   "line": 34,
   "column": 1
  },
  {
   "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
   "line": 44,
   "column": 1
  },
  {
   "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
   "line": 50,
   "column": 1
  },
  {
   "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
   "line": 56,
   "column": 1
  }
 ],
 "symbol": null,
 "message": "no member named 'clang' in the global namespace",
 "entities": [
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::RecursiveASTVisitor",
   "kind": "class_template",
   "key": "955a86cc105bff99306f979d36ac966c868762cc6fa57db0edbb4f682560532b",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "a30989199523fa2ad784a6360eef709d88f2850ae56e6abedfc3de206cee1da2",
 "tried": [
  {
   "spelling": "::clang::detail::isSameMethod",
   "refuted_by": [
    "sema_no_member"
   ],
   "readers": {
    "count": 160,
    "first": [
     "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
     "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
     "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
     "src/clang/lib/ARCMigrate/ObjCMT.cpp",
     "src/clang/lib/ARCMigrate/TransAPIUses.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::detail::isSameMethod",
   "command": null,
   "effect": "clang::detail::isSameMethod does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::RecursiveASTVisitor",
   "command": null,
   "effect": "clang::RecursiveASTVisitor does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   629  #define STMT(CLASS, PARENT)                                                    \
   630  case Stmt::CLASS##Class:                                                     \
>  631  if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \
   632  &Derived::Traverse##CLASS)) {            \
   633  TRY_TO(WalkUpFrom##CLASS(static_cast<CLANG_NODE_NAME(CLASS) *>(S)));                      \
```

### 5. 142 readers, `src/clang/include/clang/Sema/SemaConcept.h:277`

```json
{
 "id": "04fd0ec892bfb7a4",
 "class": "spelling",
 "kind": "sema_undeclared_var_use",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 142,
  "first": [
   "src/clang/examples/Attribute/Attribute.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ARCMT.cpp"
  ],
  "witness": "src/clang/lib/Sema/CheckExprLifetime.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Sema/SemaConcept.h",
  "line": 277,
  "column": 10
 },
 "symbol": null,
 "message": "use of undeclared identifier 'clang'",
 "entities": [
  {
   "name": "clang::subsumes",
   "kind": "function_template",
   "key": "242c8be90c309f2765893f12527b05d0e875ae5ac4a4af34c94112158e3d3c34",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::subsumes",
   "kind": "function_template",
   "key": "2edbf10191b7d4b89f8ec0c78ce7bd9b5f5c6eefb2bb18fea1b05504bf1d0974",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::FoldExpandedConstraint",
   "kind": "class",
   "key": "e11e7a0dddb3d5619e6e160f16426bd18fc2ae4cde3bd14cce393925b919fc98",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "bb04f184139793e34c2bddc6ccdf4f51db31a4627eae72725774d4d0b422e95a",
 "tried": [
  {
   "spelling": "clang::subsumes",
   "refuted_by": [
    "sema_undeclared_var_use"
   ],
   "readers": {
    "count": 142,
    "first": [
     "src/clang/examples/Attribute/Attribute.cpp",
     "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
     "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
     "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
     "src/clang/lib/ARCMigrate/ARCMT.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::subsumes",
   "command": null,
   "effect": "clang::subsumes does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::subsumes",
   "command": null,
   "effect": "clang::subsumes does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::FoldExpandedConstraint",
   "command": null,
   "effect": "clang::FoldExpandedConstraint does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   275  NormalForm PDNF = makeDNF(this->Constraint);
   276  NormalForm QCNF = makeCNF(Other.Constraint);
>  277  return clang::subsumes(PDNF, QCNF, E);
   278  }
   279  
```

### 6. 117 readers, `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:234`

```json
{
 "id": "fd8425a946b8a864",
 "class": "spelling",
 "kind": "sema_no_member",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 117,
  "first": [
   "src/clang/lib/ASTMatchers/ASTMatchFinder.cpp",
   "src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp",
   "src/clang/lib/ASTMatchers/Dynamic/Diagnostics.cpp",
   "src/clang/lib/ASTMatchers/Dynamic/Marshallers.cpp",
   "src/clang/lib/ASTMatchers/Dynamic/Parser.cpp"
  ],
  "witness": "src/clang/lib/ASTMatchers/Dynamic/Diagnostics.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h",
  "line": 234,
  "column": 18
 },
 "uses": 22,
 "used_at": [
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 247,
   "column": 1
  },
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 268,
   "column": 1
  },
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 631,
   "column": 1
  },
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 653,
   "column": 1
  },
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 676,
   "column": 1
  }
 ],
 "symbol": null,
 "message": "no member named 'clang' in the global namespace",
 "entities": [
  {
   "name": "clang::ast_matchers::internal::matcher_isStaticStorageClassMatcher",
   "kind": "class_template",
   "key": "0ab752dc6be3abec6c54b90748402c2fc481843e7a35e2195ae865feb9aff690",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::MatcherInterface",
   "kind": "class_template",
   "key": "10f2a544013ca2c7d217157a3359778bb6c43ee21224885f40ba446d21ef6afd",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isPublicMatcher",
   "kind": "class_template",
   "key": "13b0c9acee1776caf6a7272bb59b5c187a190cdc078acfc63ea0b553d9b9f394",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isExpansionInMainFileMatcher",
   "kind": "class_template",
   "key": "15925a33c40df5090321c619bb8d31a1aa57c38beeaf4e550ddd8b0dd67a9923",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isInlineMatcher",
   "kind": "class_template",
   "key": "1a53aaa74b9d670906499e6316027b45af45e025f0bb3bd40679fac0659f3606",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isPrivateMatcher",
   "kind": "class_template",
   "key": "2a987f91cda27dbe8069b4f0b571712e3f40ee0b5dfbb205f923702f7a2b009f",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isExplicitTemplateSpecializationMatcher",
   "kind": "class_template",
   "key": "2d0efcecd22535d57e6195d254e3085f3b48824a5d94ebcde7aaeee20b28364a",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isConstevalMatcher",
   "kind": "class_template",
   "key": "35db16f4dd58b3498e9efb65d091ae3f5adc1a8355a6086f05aa417792b4ffd0",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isImplicitMatcher",
   "kind": "class_template",
   "key": "39330b64351bb90f1a8387c8bdfb3eba6188ecfa2680365600205297c686edf7",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isExpansionInSystemHeaderMatcher",
   "kind": "class_template",
   "key": "3c6a566ed1cf4625fd4f0ddc68deb99c38b760c023c5ad1ed7ad92b49177e25b",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isDefinitionMatcher",
   "kind": "class_template",
   "key": "5fc8395249c529b91956c9784279139a97e242e70a6a6ca3d0f7bf9ebda6ca67",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isProtectedMatcher",
   "kind": "class_template",
   "key": "5fec398ee0bab96c3487f4b63615bc2114ce38f8195f77c6e79d898f825be96f",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isArrowMatcher",
   "kind": "class_template",
   "key": "666c5c47a329db4ad4159f645f2546e178a838d5ee844d5876f6170a44193d51",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isExternCMatcher",
   "kind": "class_template",
   "key": "683917454c4042be42c3338479825f0d6dba3bff4239a3108175875a78a28374",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isAssignmentOperatorMatcher",
   "kind": "class_template",
   "key": "6c8d059a65905b9a7cb76676ed8502834aee6eaed79e5fefd02b7e10f87d883b",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isNoThrowMatcher",
   "kind": "class_template",
   "key": "7a4c5a8a52b52bdb2222ddddf26131e59d4063bf730e223d34ea371a9dbb1d3b",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isExplicitMatcher",
   "kind": "class_template",
   "key": "7dec4dae2b7709154f7660861a5d133240ee99804e3e090d3598902b90b44894",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_hasDynamicExceptionSpecMatcher",
   "kind": "class_template",
   "key": "969bb752894fbbd8ad07605b3bdb7654b36137c2feb1ebef54a66ded586d8072",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::matcher_isComparisonOperatorMatcher",
   "kind": "class_template",
   "key": "9d09077263405ebf4a1eae2c07b4bf4257fe43a926866ea25c23ac14afb38b51",
   "role": "subje
```

```cpp
   232  template <typename NodeType>                                                 \
   233  class matcher_##DefineMatcher##Matcher                                       \
>  234  : public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \
   235  public:                                                                      \
   236  bool matches(const NodeType &Node,                                         \
```

### 7. 78 readers, `src/clang/lib/CodeGen/CGBuilder.h:251`

```json
{
 "id": "61ba47ad0d2c6576",
 "class": "spelling",
 "kind": "sema_invalid_operands",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 78,
  "first": [
   "src/clang/lib/CodeGen/ABIInfo.cpp",
   "src/clang/lib/CodeGen/ABIInfoImpl.cpp",
   "src/clang/lib/CodeGen/CGAtomic.cpp",
   "src/clang/lib/CodeGen/CGBlocks.cpp",
   "src/clang/lib/CodeGen/CGBuiltin.cpp"
  ],
  "witness": "src/clang/lib/CodeGen/ABIInfo.cpp"
 },
 "place": {
  "file": "src/clang/lib/CodeGen/CGBuilder.h",
  "line": 251,
  "column": 53
 },
 "symbol": null,
 "message": "invalid operands to binary expression ('uint64_t' (aka 'unsigned long') and 'CharUnits')",
 "entities": [
  {
   "name": "clang::CodeGen::CGBuilderTy",
   "kind": "class",
   "key": "4bb751015283ae4aacffe71515bed38f2e5ffb8c4a9dae043304186a5f251ed4",
   "role": "enclosing",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "f48e5de2fa7e935845560c59488d1c6f537e6e171455feb747e52cede6eb1861",
 "tried": [],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::CodeGen::CGBuilderTy",
   "command": null,
   "effect": "clang::CodeGen::CGBuilderTy does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   249  {getSize(CharUnits::Zero()), getSize(Index)}, Name),
   250  ElTy->getElementType(),
>  251  Addr.getAlignment().alignmentAtOffset(Index * EltSize),
   252  Addr.isKnownNonNull());
   253  }
```

### 8. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:237`

```json
{
 "id": "500f03730591c502",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/ErrorOr.h",
  "line": 237,
  "column": 46
 },
 "symbol": null,
 "message": "Changed: llvm::ErrorOr::getStorage()",
 "entities": [
  {
   "name": "llvm::ErrorOr::getStorage()",
   "kind": null,
   "key": "faf5bb52e4e4c47cb4d197a6b8b181a8129bf5cd36e83d05381b4fc5caf2ae83",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "91d947464b2d13e78cbb9036a28ecbce31434e6ccf0760231237901049ddcbbf",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   235  storage_type *getStorage() {
   236  assert(!HasError && "Cannot get value when an error exists!");
>  237  return reinterpret_cast<storage_type *>(&TStorage);
   238  }
   239  
```

### 9. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:242`

```json
{
 "id": "ea5451825e743cde",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/ErrorOr.h",
  "line": 242,
  "column": 52
 },
 "symbol": null,
 "message": "Changed: llvm::ErrorOr::getStorage() const",
 "entities": [
  {
   "name": "llvm::ErrorOr::getStorage() const",
   "kind": null,
   "key": "a4fc8b94232adc0e650c704ace579a491dbe0a6deec0b3181bb7f50d12f04b9e",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "3428e1bd4299e026b20bfa56221def6ac25aa5b2703ea99979b4db5fcdbca7f1",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   240  const storage_type *getStorage() const {
   241  assert(!HasError && "Cannot get value when an error exists!");
>  242  return reinterpret_cast<const storage_type *>(&TStorage);
   243  }
   244  
```

### 10. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:233`

```json
{
 "id": "0dfcb9030b564b6f",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/ErrorOr.h",
  "line": 233,
  "column": 60
 },
 "symbol": null,
 "message": "Changed: llvm::ErrorOr::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const",
 "entities": [
  {
   "name": "llvm::ErrorOr::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const",
   "kind": null,
   "key": "04f8fd55c40c5d4472ebbca2b6802b62f95876bf296077ddf16005823d09c503",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "ae70c316c20ad0ad96659de6b44c3ef6707556054ab834f2b62642f825294d64",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   231  }
   232  
>  233  const_pointer toPointer(const wrap *Val) const { return &Val->get(); }
   234  
   235  storage_type *getStorage() {
```

### 11. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:230`

```json
{
 "id": "675520d7be29949d",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/ErrorOr.h",
  "line": 230,
  "column": 13
 },
 "symbol": null,
 "message": "Changed: llvm::ErrorOr::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *)",
 "entities": [
  {
   "name": "llvm::ErrorOr::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *)",
   "kind": null,
   "key": "8fef0b93c7f126c2eb311f09a08c16bb8186dd616297b567649ce8bae8e89d5c",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "9cd41eb362248ca7ce63af87503e456dd97e7497a8598c498f86f8f914ef66b8",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   228  
   229  pointer toPointer(wrap *Val) {
>  230  return &Val->get();
   231  }
   232  
```

### 12. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:163`

```json
{
 "id": "42e5560bf7e99d2d",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/MapVector.h",
  "line": 163,
  "column": 66
 },
 "symbol": null,
 "message": "Changed: llvm::MapVector::contains(const type-parameter-0-0 &) const",
 "entities": [
  {
   "name": "llvm::MapVector::contains(const type-parameter-0-0 &) const",
   "kind": null,
   "key": "733fd7009b5381805246f1f4a60e1d9893a2cc10330df74f306f9d96237cee7f",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "73cfc4ae5324aa81206cd603102dd4abcaea3362cf9bdef35093f6facf522342",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   161  }
   162  
>  163  bool contains(const KeyT &Key) const { return Map.find(Key) != Map.end(); }
   164  
   165  size_type count(const KeyT &Key) const { return contains(Key) ? 1 : 0; }
```

### 13. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:214`

```json
{
 "id": "219cfaadf4030577",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/MapVector.h",
  "line": 214,
  "column": 21
 },
 "symbol": null,
 "message": "Changed: llvm::MapVector::erase(const type-parameter-0-0 &)",
 "entities": [
  {
   "name": "llvm::MapVector::erase(const type-parameter-0-0 &)",
   "kind": null,
   "key": "fe25637c61dd4d5e14c78b0c5e8b6354e32af30f5a2e0e163c7b208e3adef6d2",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "a132abe54583eddaa9386217c5de4c284f86bfd230b65977c9e265426eab3130",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   212  size_type erase(const KeyT &Key) {
   213  auto Iterator = find(Key);
>  214  if (Iterator == end())
   215  return 0;
   216  erase(Iterator);
```

### 14. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:196`

```json
{
 "id": "8bb33ffa75553f04",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/MapVector.h",
  "line": 196,
  "column": 17
 },
 "symbol": null,
 "message": "Changed: llvm::MapVector::erase(typename type-parameter-0-3::iterator)",
 "entities": [
  {
   "name": "llvm::MapVector::erase(typename type-parameter-0-3::iterator)",
   "kind": null,
   "key": "8166622ec14e9cde07d9d01e745c4e5c74df5bb22334ccec5280968bdb28ff47",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "4ec7bbc448ab40732912fe4f3d64783874e799a7366c3f21e9df6850e472d2b3",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   194  Map.erase(Iterator->first);
   195  auto Next = Vector.erase(Iterator);
>  196  if (Next == Vector.end())
   197  return Next;
   198  
```

### 15. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:169`

```json
{
 "id": "400ca69dd299d461",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/MapVector.h",
  "line": 169,
  "column": 19
 },
 "symbol": null,
 "message": "Changed: llvm::MapVector::find(const type-parameter-0-0 &)",
 "entities": [
  {
   "name": "llvm::MapVector::find(const type-parameter-0-0 &)",
   "kind": null,
   "key": "bb502e06f90e8771dbc9a3717eb8137e4de5d08c528dea7e4d80ca4fb08ab2fe",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "152b86aa9a6b0b0efaeb3b283bf4e2c57cfc953a2034192aa256015384c59327",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   167  iterator find(const KeyT &Key) {
   168  typename MapType::const_iterator Pos = Map.find(Key);
>  169  return Pos == Map.end()? Vector.end() :
   170  (Vector.begin() + Pos->second);
   171  }
```

### 16. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:175`

```json
{
 "id": "4cf13c44951cc293",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/MapVector.h",
  "line": 175,
  "column": 19
 },
 "symbol": null,
 "message": "Changed: llvm::MapVector::find(const type-parameter-0-0 &) const",
 "entities": [
  {
   "name": "llvm::MapVector::find(const type-parameter-0-0 &) const",
   "kind": null,
   "key": "391edf1ce01b6e4b1452da76c85954f38000a1018b81c66518dcf8144c777d4e",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "3cb04d8085ffec5a8ce8f44696b22647bee1dac9267225a080199de3530d433e",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   173  const_iterator find(const KeyT &Key) const {
   174  typename MapType::const_iterator Pos = Map.find(Key);
>  175  return Pos == Map.end()? Vector.end() :
   176  (Vector.begin() + Pos->second);
   177  }
```

### 17. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:114`

```json
{
 "id": "b19c6b33f122c7d6",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/MapVector.h",
  "line": 114,
  "column": 19
 },
 "symbol": null,
 "message": "Changed: llvm::MapVector::lookup(const type-parameter-0-0 &) const",
 "entities": [
  {
   "name": "llvm::MapVector::lookup(const type-parameter-0-0 &) const",
   "kind": null,
   "key": "9fe458901698ecded2aee26536f37ab67dac7b4f2104ba2a74eaa70b877538d6",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "be8743d12c3caac07f6220c40c75eb1169534fd8f4abc308172a6490b466ddec",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   112  "Cannot call lookup() if ValueT is not copyable.");
   113  typename MapType::const_iterator Pos = Map.find(Key);
>  114  return Pos == Map.end()? ValueT() : Vector[Pos->second].second;
   115  }
   116  
```

### 18. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:273`

```json
{
 "id": "b2f84884b8671c75",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringMap.h",
  "line": 273,
  "column": 60
 },
 "symbol": null,
 "message": "Changed: llvm::StringMap::contains(llvm::StringRef) const",
 "entities": [
  {
   "name": "llvm::StringMap::contains(llvm::StringRef) const",
   "kind": null,
   "key": "bee371c045e7cbb2c66ef61bc0632664a05734c7fe38056460ee667d5361c541",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "8ae58439b03fcf88ad7a2c49550b99c2fb173974d102f1add47c0bc30df9f3f3",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   271  
   272  /// contains - Return true if the element is in the map, false otherwise.
>  273  bool contains(StringRef Key) const { return find(Key) != end(); }
   274  
   275  /// count - Return 1 if the element is in the map, 0 otherwise.
```

### 19. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:418`

```json
{
 "id": "5f59c64c0cbd21da",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringMap.h",
  "line": 418,
  "column": 13
 },
 "symbol": null,
 "message": "Changed: llvm::StringMap::erase(llvm::StringMapIterator<type-parameter-0-0>)",
 "entities": [
  {
   "name": "llvm::StringMap::erase(llvm::StringMapIterator<type-parameter-0-0>)",
   "kind": null,
   "key": "cdd826b8d879fcaa3ac791ebb7f991192535e01f02163162ddcd4f229d07c027",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "98349ad39ec02677cb9028a2507fc861bd332d42ad4122fa49816bb905d5a36b",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   416  void erase(iterator I) {
   417  MapEntryTy &V = *I;
>  418  remove(&V);
   419  V.Destroy(getAllocator());
   420  }
```

### 20. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:424`

```json
{
 "id": "cf0024bbde18fc6d",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringMap.h",
  "line": 424,
  "column": 14
 },
 "symbol": null,
 "message": "Changed: llvm::StringMap::erase(llvm::StringRef)",
 "entities": [
  {
   "name": "llvm::StringMap::erase(llvm::StringRef)",
   "kind": null,
   "key": "ad0ff8e72701a781e948f036d844ab038479d696b05ebda62402cc222911f20b",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "2f53abef46dc52d0c4438bdce21b98ca96699491a9bad375eabc802c1ab3e684",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   422  bool erase(StringRef Key) {
   423  iterator I = find(Key);
>  424  if (I == end())
   425  return false;
   426  erase(I);
```

### 21. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:255`

```json
{
 "id": "069ce6c27a53ae72",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringMap.h",
  "line": 255,
  "column": 17
 },
 "symbol": null,
 "message": "Changed: llvm::StringMap::lookup(llvm::StringRef) const",
 "entities": [
  {
   "name": "llvm::StringMap::lookup(llvm::StringRef) const",
   "kind": null,
   "key": "7193830edcbed15af99c6090a9596e3b80df944e818cc926dc853f7603ba30f6",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "fd300a24a4c36871a5c7ce308e46125baa18e21f11f1ada21d5e39b124fe718c",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   253  ValueTy lookup(StringRef Key) const {
   254  const_iterator Iter = find(Key);
>  255  if (Iter != end())
   256  return Iter->second;
   257  return ValueTy();
```

### 22. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:303`

```json
{
 "id": "c8155cf9c8134490",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringMap.h",
  "line": 303,
  "column": 67
 },
 "symbol": null,
 "message": "Changed: llvm::StringMap::operator!=(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const",
 "entities": [
  {
   "name": "llvm::StringMap::operator!=(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const",
   "kind": null,
   "key": "e0f54d5445b10ea071ffb2d7c85c00f077459913bc265d787d603f523c6e2709",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "3a7ae4939266b98390fb01b1d90811b8ddfe582c590d3618be54efc1f1f28b46",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   301  }
   302  
>  303  bool operator!=(const StringMap &RHS) const { return !(*this == RHS); }
   304  
   305  /// insert - Insert the specified key/value pair into the map.  If the key
```

### 23. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:285`

```json
{
 "id": "7d3023749cb061b7",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringMap.h",
  "line": 285,
  "column": 19
 },
 "symbol": null,
 "message": "Changed: llvm::StringMap::operator==(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const",
 "entities": [
  {
   "name": "llvm::StringMap::operator==(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const",
   "kind": null,
   "key": "143639ee246cc2c89f94787a3f80d21456b3db00a668eb3e6d456c71a5844cff",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "7823c73b7819defce67c1035d1965ce05f433d64d6f419b6bb95333f8d666abd",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   283  /// equal - check whether both of the containers are equal.
   284  bool operator==(const StringMap &RHS) const {
>  285  if (size() != RHS.size())
   286  return false;
   287  
```

### 24. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:454`

```json
{
 "id": "1fcf7369c884be94",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringMap.h",
  "line": 454,
  "column": 23
 },
 "symbol": null,
 "message": "Changed: llvm::StringMapIterBase::friend llvm::operator==(const type-parameter-0-0 &, const type-parameter-0-0 &)",
 "entities": [
  {
   "name": "llvm::StringMapIterBase::friend llvm::operator==(const type-parameter-0-0 &, const type-parameter-0-0 &)",
   "kind": null,
   "key": "bfb8b3b755fbe24a73c80866608749d33aebb1e5334c4fa55c4f0311f9420592",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "2bf52856ff4a48dcc121e29e10ad6b2a81c46221ecb1552fbc57eaf1bed3aa6e",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   452  
   453  friend bool operator==(const DerivedTy &LHS, const DerivedTy &RHS) {
>  454  return LHS.Ptr == RHS.Ptr;
   455  }
   456  
```

### 25. 22 readers, `src/llvm/include/llvm/ADT/StringSet.h:55`

```json
{
 "id": "d29650d26e125400",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 22,
  "first": [
   "src/clang/lib/AST/Comment.cpp",
   "src/clang/lib/AST/Interp/EvaluationResult.cpp",
   "src/clang/lib/AST/Interp/MemberPointer.cpp",
   "src/clang/lib/AST/QualTypeNames.cpp",
   "src/clang/lib/AST/Randstruct.cpp"
  ],
  "witness": "src/clang/lib/AST/Comment.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringSet.h",
  "line": 55,
  "column": 70
 },
 "symbol": null,
 "message": "Changed: llvm::StringSet::contains(llvm::StringRef) const",
 "entities": [
  {
   "name": "llvm::StringSet::contains(llvm::StringRef) const",
   "kind": null,
   "key": "e700b28f7964fef0446abe3a41b03d6c8647dd72fba3819e1c3c9f2b284fdacc",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::extractapi::DeclarationFragmentsBuilder",
   "kind": "class",
   "key": "4c9f5532a1bb5b4ea3c99575c7a6cbea9bf5665047d3bca6059cacea23ad5885",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::partitionIntoIntervalsImpl",
   "kind": "function_template",
   "key": "4f45c6fb92258ef338909420c24fcb2748d312f65fb6670da4f7d904ce6c4a63",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::internal::buildInterval",
   "kind": "function_template",
   "key": "625a051f522eaa6bca603da08d78865a9bef6008e86d9309225d20c94325fa40",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ento::removeDeadImpl",
   "kind": "function_template",
   "key": "2f0003d3a703ca5b22a5c11f9fee6500f72d5948babcca31408c749fcc7ffb3f",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/lib/StaticAnalyzer/Core/DynamicType.cpp"
  },
  {
   "name": "clang::internal::fillIntervalNode",
   "kind": "function_template",
   "key": "e5968f5822866b5b58c7ccff53bbdf255cab9c127c92502547896986cfd23f6c",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "c4fb930204d1b3dfa8dbd8f65986d4d3a1c0508cb2ec3a893201fa4318918a68",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
    53  
    54  /// Check if the set contains the given \c key.
>   55  bool contains(StringRef key) const { return Base::FindKey(key) != -1; }
    56  };
    57  
```

## 7. The 15 most frequent first errors

different texts 8

| Images | First error | Its most frequent place | Images there | The line in the source | The line in the image | One reader |
|---|---|---|---|---|---|---|
| 522 | expected namespace name | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` | 132 | `using namespace clang;` | `using namespace clang;` | `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp` |
| 222 | no member named 'clang' in the global namespace | `src/clang/include/clang/AST/RecursiveASTVisitor.h:631` | 118 | `if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \` | `if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \` | `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp` |
| 134 | expected identifier | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:70` | 134 | `PurgeStmt, "statement",` | `::llvm::PurgeStmt, "statement",` | `src/clang/lib/Analysis/plugins/CheckerDependencyHandling/CheckerDependencyHandling.cpp` |
| 93 | use of undeclared identifier 'clang' | `src/clang/include/clang/Sema/SemaConcept.h:277` | 92 | `return clang::subsumes(PDNF, QCNF, E);` | `return clang::subsumes(PDNF, QCNF, E);` | `src/clang/examples/Attribute/Attribute.cpp` |
| 78 | invalid operands to binary expression ('uint64_t' (aka 'unsigned long') and 'CharUnits') | `src/clang/lib/CodeGen/CGBuilder.h:251` | 78 | `Addr.getAlignment().alignmentAtOffset(Index * EltSize),` | `Addr.getAlignment().alignmentAtOffset(Index * EltSize),` | `src/clang/lib/CodeGen/ABIInfo.cpp` |
| 3 | out-of-line declaration of 'createHTMLDiagnosticConsumer' does not match any declaration in namespace 'llvm::ento' | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:29` | 3 | `createHTMLDiagnosticConsumer)` | `::llvm::ento::createHTMLDiagnosticConsumer)` | `src/clang/lib/StaticAnalyzer/Core/HTMLDiagnostics.cpp` |
| 1 | no matching function for call to 'abs' | `src/clang/lib/AST/CommentSema.cpp:1018` | 1 | `unsigned MinPossibleEditDistance = abs((int)Name.size() - (int)Typo.size());` | `unsigned MinPossibleEditDistance = abs((int)Name.size() - (int)Typo.size());` | `src/clang/lib/AST/CommentSema.cpp` |
| 1 | reference to 'MacroDefinitionRecord' is ambiguous | `src/clang/lib/ExtractAPI/API.cpp:148` | 1 | `void MacroDefinitionRecord::anchor() {}` | `void MacroDefinitionRecord::anchor() {}` | `src/clang/lib/ExtractAPI/API.cpp` |

first errors by file of their place: `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def` 137, `src/clang/include/clang/Frontend/CommandLineSourceLoc.h` 132, `src/clang/include/clang/AST/RecursiveASTVisitor.h` 118, `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h` 104, `src/clang/include/clang/Sema/SemaConcept.h` 92, `src/clang/lib/CodeGen/CGBuilder.h` 78, `src/clang/lib/AST/ExprConstShared.h` 5, `src/clang/include/clang/Analysis/RetainSummaryManager.h` 3, `src/clang/lib/Tooling/Syntax/Nodes.cpp` 1, `src/clang/lib/Driver/ToolChains/ZOS.cpp` 1, `src/clang/lib/Basic/Builtins.cpp` 1, `src/clang/lib/AST/FormatString.cpp` 1

## 8. `clang::subsumes`, SemaConcept.h:277

items at SemaConcept.h or that name `subsumes`: 1

```json
{
 "id": "04fd0ec892bfb7a4",
 "class": "spelling",
 "kind": "sema_undeclared_var_use",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 142,
  "first": [
   "src/clang/examples/Attribute/Attribute.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ARCMT.cpp"
  ],
  "witness": "src/clang/lib/Sema/CheckExprLifetime.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Sema/SemaConcept.h",
  "line": 277,
  "column": 10
 },
 "symbol": null,
 "message": "use of undeclared identifier 'clang'",
 "entities": [
  {
   "name": "clang::subsumes",
   "kind": "function_template",
   "key": "242c8be90c309f2765893f12527b05d0e875ae5ac4a4af34c94112158e3d3c34",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::subsumes",
   "kind": "function_template",
   "key": "2edbf10191b7d4b89f8ec0c78ce7bd9b5f5c6eefb2bb18fea1b05504bf1d0974",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::FoldExpandedConstraint",
   "kind": "class",
   "key": "e11e7a0dddb3d5619e6e160f16426bd18fc2ae4cde3bd14cce393925b919fc98",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "bb04f184139793e34c2bddc6ccdf4f51db31a4627eae72725774d4d0b422e95a",
 "tried": [
  {
   "spelling": "clang::subsumes",
   "refuted_by": [
    "sema_undeclared_var_use"
   ],
   "readers": {
    "count": 142,
    "first": [
     "src/clang/examples/Attribute/Attribute.cpp",
     "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
     "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
     "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
     "src/clang/lib/ARCMigrate/ARCMT.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::subsumes",
   "command": null,
   "effect": "clang::subsumes does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::subsumes",
   "command": null,
   "effect": "clang::subsumes does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::FoldExpandedConstraint",
   "command": null,
   "effect": "clang::FoldExpandedConstraint does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   275  NormalForm PDNF = makeDNF(this->Constraint);
   276  NormalForm QCNF = makeCNF(Other.Constraint);
>  277  return clang::subsumes(PDNF, QCNF, E);
   278  }
   279  
```

refutations that name it: 142, by reason {'diagnostic': 142}

```json
{
 "reader": "005205a5c91fb16cd445675b4174cf7eeff1de8d7fee8c7ef3ea86420098b1ed",
 "reason": "diagnostic",
 "blame": "unedited",
 "target": {
  "path": "src/clang/include/clang/Sema/SemaConcept.h",
  "lo": 10371,
  "hi": 10386,
  "slot": null
 },
 "evidence": {
  "message": "use of undeclared identifier 'clang'",
  "sites": [
   {
    "kind": "Caret",
    "path": "src/clang/include/clang/Sema/SemaConcept.h",
    "lo": 10370,
    "hi": 10370
   }
  ],
  "first": true
 }
}
```
