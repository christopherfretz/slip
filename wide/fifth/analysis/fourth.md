judgment file `site-ladders-9223372036854775808.json`; images not parsed 742, with a first error 742; list `conflicts.json`, 6723 items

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


expected namespace name: 624 images by first error
- 5 images, `src/clang/lib/AST/ExprConstShared.h:24`: expected namespace name
  - the source: `using namespace clang;`
  - the image, line 24: `using namespace clang;`
  - one reader: `src/clang/lib/AST/ExprConstant.cpp`
- 5 images, `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h:11`: expected namespace name
  - the source: `using namespace clang;`
  - the image, line 11: `using namespace clang;`
  - one reader: `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksBinaryOperator.cpp`
- 4 images, `src/clang/include/clang/Analysis/RetainSummaryManager.h:30`: expected namespace name
  - the source: `using namespace clang;`
  - the image, line 30: `using namespace clang;`
  - one reader: `src/clang/lib/ARCMigrate/ObjCMT.cpp`

undeclared identifier 'clang': 1 images by first error
- 1 images, `src/clang/unittests/Driver/MultilibTest.cpp:23`: use of undeclared identifier 'clang'
  - the source: `using namespace clang::driver;`
  - the image, line 23: `using namespace clang::driver;`
  - one reader: `src/clang/unittests/Driver/MultilibTest.cpp`

any other first error that names 'clang' alone: 116 images by first error
- 116 images, `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410`: no member named 'clang' in the global namespace
  - the source: `extern const ::clang::ast_matchers::internal::                               \`
  - the image, line 410: `extern const ::clang::ast_matchers::internal::                               \`
  - one reader: `src/clang/lib/ASTMatchers/ASTMatchFinder.cpp`

## 3. W3: the judgment over time

judgment from minute 79.2 to 108.0, 173 samples

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 23.5 | 34 | 1.4 | 19.3 |
| 2 to 4 | 22.8 | 25 | 2.0 | 27.6 |
| 4 to 6 | 23.0 | 26 | 2.4 | 24.6 |
| 6 to 8 | 24.2 | 27 | 2.2 | 28.0 |
| 8 to 10 | 22.2 | 28 | 2.2 | 27.9 |
| 10 to 12 | 22.7 | 24 | 2.4 | 28.7 |
| 12 to 14 | 22.6 | 24 | 2.2 | 28.4 |
| 14 to 16 | 21.8 | 25 | 2.7 | 31.2 |
| 16 to 18 | 23.4 | 26 | 2.8 | 28.1 |
| 18 to 20 | 22.4 | 26 | 2.5 | 29.9 |
| 20 to 22 | 23.2 | 28 | 2.3 | 31.8 |
| 22 to 24 | 22.9 | 24 | 3.0 | 32.1 |
| 24 to 26 | 21.0 | 26 | 3.0 | 30.5 |
| 26 to 28 | 13.8 | 17 | 2.5 | 31.8 |
| 28 to 30 | 3.8 | 6 | 2.2 | 20.7 |

workers mean 21.6, most 34; largest worker (its own high-water mark) 3.0 GiB; all processes 32.1 GiB
peak of one worker by the log: least 0.1, middle 0.6, most 3.0 GiB (1242 jobs)

## 4. W4: the list of the judgment beside the final list

| | judgment 1 | final |
|---|---|---|
| items | 6723 | 6723 |
| roots | 1163 | 1163 |
| conflicts | 0 | 0 |
| gaps | 6723 | 6723 |
| classes | `{"spelling": 6723, "collision/declaration": 0, "collision/binding": 0, "proof": 0, "unattributed": 0}` | `{"spelling": 6723, "collision/declaration": 0, "collision/binding": 0, "proof": 0, "unattributed": 0}` |
| readers | `{"total": 1242, "accepted": 500, "not_parsed": 742, "refused": 0, "no_verdict": 0}` | `{"total": 1242, "accepted": 500, "not_parsed": 742, "refused": 0, "no_verdict": 0}` |

ids only in the judgment's list 0, only in the final one 0
- `conflicts.judgment-1.json`: 15220121 bytes
- `conflicts.judgment-1.txt`: 3185741 bytes
- `conflicts.json`: 15220165 bytes
- `conflicts.txt`: 3185795 bytes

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
  "witness": "src/clang/lib/Sema/SemaTemplate.cpp"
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
  "witness": "src/clang/lib/Sema/SemaTemplate.cpp"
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
    "count": 5,
    "first": [
     "src/clang/lib/AST/ItaniumMangle.cpp",
     "src/clang/lib/AST/MicrosoftMangle.cpp",
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/AST/TypePrinter.cpp",
     "src/clang/lib/Sema/SemaTemplate.cpp"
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
    "count": 5,
    "first": [
     "src/clang/lib/AST/ItaniumMangle.cpp",
     "src/clang/lib/AST/MicrosoftMangle.cpp",
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/AST/TypePrinter.cpp",
     "src/clang/lib/Sema/SemaTemplate.cpp"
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

`steps.proposed`: 264 lines by first word {'stay': 264}; lines with a renamed name 8: `stay clang::StringLiteral_clang`; `stay clang::BinaryOperator_clang`; `stay clang::UnaryOperator_clang`; `stay clang::PointerType_clang`; `stay clang::VectorType_clang`; `stay clang::ConstantExpr_clang`; `stay clang::ArrayType_clang`; `stay clang::FunctionType_clang`

`steps.next`: 282 lines by first word {'rename': 18, 'stay': 264}; lines with a renamed name 24: `rename clang::format format_clang namespace`; `rename clang::TargetOptions TargetOptions_clang class`; `rename clang::isASCII isASCII_clang function`; `rename clang::Module Module_clang class`; `rename clang::isDigit isDigit_clang function`; `rename clang::isHexDigit isHexDigit_clang function`; `rename clang::StringLiteral StringLiteral_clang class`; `rename clang::Type Type_clang class`; `rename clang::ArrayType ArrayType_clang class`; `rename clang::FunctionType FunctionType_clang class`; `rename clang::PointerType PointerType_clang class`; `rename clang::VectorType VectorType_clang class`; `rename clang::BinaryOperator BinaryOperator_clang class`; `rename clang::UnaryOperator UnaryOperator_clang class`; `rename clang::ConstantExpr ConstantExpr_clang class`; `rename clang::Value Value_clang class`; `stay clang::StringLiteral_clang`; `stay clang::BinaryOperator_clang`; `stay clang::UnaryOperator_clang`; `stay clang::PointerType_clang`

## 6. The 25 roots that block most readers

| # | Readers | Later errors | Root | Place |
|---|---|---|---|---|
| 1 | 117 | 223 | spelling / sema_no_member: no member named 'clang' in the global namespace | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410` |
| 2 | 6 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryOperator_clang needs `::llvm::BinaryOperator_clang`; clang::BinaryOperator_clang needs `BinaryOperator_clang` | `src/clang/include/clang/Basic/NodeNames.h:21` |
| 3 | 6 | 259 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::PointerType_clang needs `::llvm::PointerType_clang`; clang::PointerType_clang needs `PointerType_clang` | `src/clang/include/clang/Basic/NodeNames.h:25` |
| 4 | 6 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::StringLiteral_clang needs `::llvm::StringLiteral_clang`; clang::StringLiteral_clang needs `StringLiteral_clang` | `src/clang/include/clang/Basic/NodeNames.h:19` |
| 5 | 6 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::UnaryOperator_clang needs `::llvm::UnaryOperator_clang`; clang::UnaryOperator_clang needs `UnaryOperator_clang` | `src/clang/include/clang/Basic/NodeNames.h:22` |
| 6 | 6 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::VectorType_clang needs `::llvm::VectorType_clang`; clang::VectorType_clang needs `VectorType_clang` | `src/clang/include/clang/Basic/NodeNames.h:26` |
| 7 | 5 | 0 | spelling / parse_expected_namespace_name: expected namespace name | `src/clang/lib/AST/ExprConstShared.h:24` |
| 8 | 5 | 1 | spelling / parse_expected_namespace_name: expected namespace name | `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h:11` |
| 9 | 4 | 5 | spelling / parse_expected_namespace_name: expected namespace name | `src/clang/include/clang/Analysis/RetainSummaryManager.h:30` |
| 10 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::AddrLabelExpr needs `::llvm::AddrLabelExpr`; clang::AddrLabelExpr needs `AddrLabelExpr`; clang::AddrLabelExpr stays `AddrLabelExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:836` |
| 11 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitIndexExpr needs `::llvm::ArrayInitIndexExpr`; clang::ArrayInitIndexExpr stays `ArrayInitIndexExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:830` |
| 12 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitLoopExpr needs `::llvm::ArrayInitLoopExpr`; clang::ArrayInitLoopExpr stays `ArrayInitLoopExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:824` |
| 13 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySectionExpr needs `::llvm::ArraySectionExpr`; clang::ArraySectionExpr stays `ArraySectionExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:818` |
| 14 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySubscriptExpr needs `::llvm::ArraySubscriptExpr`; clang::ArraySubscriptExpr needs `ArraySubscriptExpr`; clang::ArraySubscriptExpr stays `ArraySubscriptExpr`, since a reader declares or pastes the name | `build/tools/clang/include/clang/AST/StmtNodes.inc:812` |
| 15 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayTypeTraitExpr needs `::llvm::ArrayTypeTraitExpr`; clang::ArrayTypeTraitExpr stays `ArrayTypeTraitExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:806` |
| 16 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::AsTypeExpr needs `::llvm::AsTypeExpr`; clang::AsTypeExpr stays `AsTypeExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:800` |
| 17 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::AtomicExpr needs `::llvm::AtomicExpr`; clang::AtomicExpr needs `AtomicExpr`; clang::AtomicExpr stays `AtomicExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:794` |
| 18 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::AttributedStmt needs `::llvm::AttributedStmt`; clang::AttributedStmt needs `AttributedStmt`; clang::AttributedStmt stays `AttributedStmt`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:866` |
| 19 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryConditionalOperator needs `::llvm::BinaryConditionalOperator`; clang::BinaryConditionalOperator stays `BinaryConditionalOperator`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:852` |
| 20 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::BlockExpr needs `::llvm::BlockExpr`; clang::BlockExpr stays `BlockExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:774` |
| 21 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::BreakStmt needs `::llvm::BreakStmt`; clang::BreakStmt needs `BreakStmt`; clang::BreakStmt stays `BreakStmt`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:1580` |
| 22 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::BuiltinBitCastExpr needs `::llvm::BuiltinBitCastExpr`; clang::BuiltinBitCastExpr stays `BuiltinBitCastExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:588` |
| 23 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::CStyleCastExpr needs `::llvm::CStyleCastExpr`; clang::CStyleCastExpr stays `CStyleCastExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:582` |
| 24 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::CUDAKernelCallExpr needs `::llvm::CUDAKernelCallExpr`; clang::CUDAKernelCallExpr stays `CUDAKernelCallExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:624` |
| 25 | 4 | 0 | spelling / place_read_two_ways: one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXAddrspaceCastExpr needs `::llvm::CXXAddrspaceCastExpr`; clang::CXXAddrspaceCastExpr stays `CXXAddrspaceCastExpr`, since a reader declares or pastes the name, or finds a local one | `build/tools/clang/include/clang/AST/StmtNodes.inc:566` |

### 1. 117 readers, `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410`

```json
{
 "id": "f6c01004e4cab0a3",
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
  "witness": "src/clang/lib/ASTMatchers/ASTMatchFinder.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h",
  "line": 410,
  "column": 18
 },
 "uses": 3,
 "used_at": [
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 7079,
   "column": 1
  },
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 7212,
   "column": 1
  },
  {
   "file": "src/clang/include/clang/ASTMatchers/ASTMatchers.h",
   "line": 7433,
   "column": 1
  }
 ],
 "symbol": null,
 "message": "no member named 'clang' in the global namespace",
 "entities": [
  {
   "name": "clang::ast_matchers::internal::TypeTraversePolymorphicMatcher",
   "kind": "class_template",
   "key": "00d254afa7924bedd54a0551d3671edf272b7628ff3cc808e8c3c58022003e0d",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::pointeeLoc",
   "kind": "variable",
   "key": "79cef21deb56d3be01e74c06c9256c97ce247582d83abfc74da2513bb6b6517c",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::hasValueTypeLoc",
   "kind": "variable",
   "key": "9b5a63c9da75d48d446d51a331a1cab9e85810b2d244eb6236161524847ac06f",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::hasElementTypeLoc",
   "kind": "variable",
   "key": "a88ee3f83dfa7b063ed564043029ccba905231393d893ef88ed29ed0a8797465",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::TypeMatcherhasElementTypeGetter",
   "kind": "class_template",
   "key": "0e3ec9d5cc9846f945d93b4375f6727433d2510f11f40af6090fc28110372535",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::hasElementType",
   "kind": "variable",
   "key": "247df5c6f6f8e869bb77fc2b368fb9670abeeba6bd0d498a1163ebe51f137f2c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::TypeLocMatcherhasElementTypeGetter",
   "kind": "class_template",
   "key": "da65e516523cee43f9980ca6e793e21d27412268c7c6f9b3e8c7c82c808ff308",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "965082888cec5227f6605560a97ebf26c0723da11015022de6a063a34fe24594",
 "tried": [
  {
   "spelling": "::clang::ast_matchers::internal::                               \\\n      TypeTraversePolymorphicMatcher",
   "refuted_by": [
    "sema_no_member"
   ],
   "readers": {
    "count": 117,
    "first": [
     "src/clang/lib/ASTMatchers/ASTMatchFinder.cpp",
     "src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp",
     "src/clang/lib/ASTMatchers/Dynamic/Diagnostics.cpp",
     "src/clang/lib/ASTMatchers/Dynamic/Marshallers.cpp",
     "src/clang/lib/ASTMatchers/Dynamic/Parser.cpp"
    ]
   }
  }
 ],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::ast_matchers::internal::TypeTraversePolymorphicMatcher",
   "command": null,
   "effect": "clang::ast_matchers::internal::TypeTraversePolymorphicMatcher does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::ast_matchers::pointeeLoc",
   "command": null,
   "effect": "clang::ast_matchers::pointeeLoc does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::ast_matchers::hasValueTypeLoc",
   "command": null,
   "effect": "clang::ast_matchers::hasValueTypeLoc does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::ast_matchers::hasElementTypeLoc",
   "command": null,
   "effect": "clang::ast_matchers::hasElementTypeLoc does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   408  };                                                                           \
   409  }                                                                            \
>  410  extern const ::clang::ast_matchers::internal::                               \
   411  TypeTraversePolymorphicMatcher<                                          \
   412  TypeLoc,                                                             \
```

### 2. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:21`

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

```cpp
    19  #define CLANG_NODE_IS_StringLiteral ~, StringLiteral_clang
    20  #define CLANG_NODE_IS_ConstantExpr ~, ConstantExpr_clang
>   21  #define CLANG_NODE_IS_BinaryOperator ~, BinaryOperator_clang
    22  #define CLANG_NODE_IS_UnaryOperator ~, UnaryOperator_clang
    23  #define CLANG_NODE_IS_ArrayType ~, ArrayType_clang
```

### 3. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:25`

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
    "count": 5,
    "first": [
     "src/clang/lib/AST/ItaniumMangle.cpp",
     "src/clang/lib/AST/MicrosoftMangle.cpp",
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/AST/TypePrinter.cpp",
     "src/clang/lib/Sema/SemaTemplate.cpp"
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

```cpp
    23  #define CLANG_NODE_IS_ArrayType ~, ArrayType_clang
    24  #define CLANG_NODE_IS_FunctionType ~, FunctionType_clang
>   25  #define CLANG_NODE_IS_PointerType ~, PointerType_clang
    26  #define CLANG_NODE_IS_VectorType ~, VectorType_clang
    27  #define CLANG_NODE_IS_Type ~, Type_clang
```

### 4. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:19`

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

```cpp
    17  #define LLVM_CLANG_BASIC_NODENAMES_H
    18  
>   19  #define CLANG_NODE_IS_StringLiteral ~, StringLiteral_clang
    20  #define CLANG_NODE_IS_ConstantExpr ~, ConstantExpr_clang
    21  #define CLANG_NODE_IS_BinaryOperator ~, BinaryOperator_clang
```

### 5. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:22`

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

```cpp
    20  #define CLANG_NODE_IS_ConstantExpr ~, ConstantExpr_clang
    21  #define CLANG_NODE_IS_BinaryOperator ~, BinaryOperator_clang
>   22  #define CLANG_NODE_IS_UnaryOperator ~, UnaryOperator_clang
    23  #define CLANG_NODE_IS_ArrayType ~, ArrayType_clang
    24  #define CLANG_NODE_IS_FunctionType ~, FunctionType_clang
```

### 6. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:26`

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
    "count": 5,
    "first": [
     "src/clang/lib/AST/ItaniumMangle.cpp",
     "src/clang/lib/AST/MicrosoftMangle.cpp",
     "src/clang/lib/AST/Type.cpp",
     "src/clang/lib/AST/TypePrinter.cpp",
     "src/clang/lib/Sema/SemaTemplate.cpp"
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

```cpp
    24  #define CLANG_NODE_IS_FunctionType ~, FunctionType_clang
    25  #define CLANG_NODE_IS_PointerType ~, PointerType_clang
>   26  #define CLANG_NODE_IS_VectorType ~, VectorType_clang
    27  #define CLANG_NODE_IS_Type ~, Type_clang
    28  #define CLANG_NODE_NAME_2(Ignored, Name, ...) Name
```

### 7. 5 readers, `src/clang/lib/AST/ExprConstShared.h:24`

```json
{
 "id": "3549834824993575",
 "class": "spelling",
 "kind": "parse_expected_namespace_name",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 5,
  "first": [
   "src/clang/lib/AST/ExprConstant.cpp",
   "src/clang/lib/AST/Interp/Context.cpp",
   "src/clang/lib/AST/Interp/EvalEmitter.cpp",
   "src/clang/lib/AST/Interp/Interp.cpp",
   "src/clang/lib/AST/Interp/InterpBuiltin.cpp"
  ],
  "witness": "src/clang/lib/AST/Interp/Context.cpp"
 },
 "place": {
  "file": "src/clang/lib/AST/ExprConstShared.h",
  "line": 24,
  "column": 17
 },
 "symbol": null,
 "message": "expected namespace name",
 "entities": [
  {
   "name": null,
   "kind": null,
   "key": "10eb607288490b3523eb61336d2eacb0c36d045726645809ea855811ef39e716",
   "role": "subject",
   "side": "unknown",
   "owned": null
  }
 ],
 "entities_omitted": 0,
 "evidence": "22c128a258899e7be52012890043bb52a4d62373ba69d8e57082d236372f1c60",
 "tried": [
  {
   "spelling": "clang",
   "refuted_by": [
    "parse_expected_namespace_name"
   ],
   "readers": {
    "count": 5,
    "first": [
     "src/clang/lib/AST/ExprConstant.cpp",
     "src/clang/lib/AST/Interp/Context.cpp",
     "src/clang/lib/AST/Interp/EvalEmitter.cpp",
     "src/clang/lib/AST/Interp/Interp.cpp",
     "src/clang/lib/AST/Interp/InterpBuiltin.cpp"
    ]
   }
  }
 ],
 "resolutions": [],
 "step": "none, a gap of the tool (spelling)"
}
```

```cpp
    22  class LangOptions;
    23  } // namespace clang
>   24  using namespace clang;
    25  /// Values returned by __builtin_classify_type, chosen to match the values
    26  /// produced by GCC's builtin.
```

### 8. 5 readers, `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h:11`

```json
{
 "id": "73ad242c20450158",
 "class": "spelling",
 "kind": "parse_expected_namespace_name",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 5,
  "first": [
   "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksBinaryOperator.cpp",
   "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCallExpr.cpp",
   "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCompoundAssignOperator.cpp",
   "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksLeaf.cpp",
   "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksUnaryOperator.cpp"
  ],
  "witness": "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksBinaryOperator.cpp"
 },
 "place": {
  "file": "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h",
  "line": 11,
  "column": 17
 },
 "symbol": null,
 "message": "expected namespace name",
 "entities": [
  {
   "name": null,
   "kind": null,
   "key": "10eb607288490b3523eb61336d2eacb0c36d045726645809ea855811ef39e716",
   "role": "subject",
   "side": "unknown",
   "owned": null
  }
 ],
 "entities_omitted": 0,
 "evidence": "9037330f4fd22b668ab48e5d0a5d885320be47b135c2058ebf7e9e9fd2eb18ee",
 "tried": [
  {
   "spelling": "clang",
   "refuted_by": [
    "parse_expected_namespace_name"
   ],
   "readers": {
    "count": 5,
    "first": [
     "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksBinaryOperator.cpp",
     "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCallExpr.cpp",
     "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCompoundAssignOperator.cpp",
     "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksLeaf.cpp",
     "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksUnaryOperator.cpp"
    ]
   }
  }
 ],
 "resolutions": [],
 "step": "none, a gap of the tool (spelling)"
}
```

```cpp
     9  #include "TestVisitor.h"
    10  
>   11  using namespace clang;
    12  
    13  namespace {
```

### 9. 4 readers, `src/clang/include/clang/Analysis/RetainSummaryManager.h:30`

```json
{
 "id": "4aee3e490c9b4313",
 "class": "spelling",
 "kind": "parse_expected_namespace_name",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "not_parsed",
 "readers": {
  "count": 4,
  "first": [
   "src/clang/lib/ARCMigrate/ObjCMT.cpp",
   "src/clang/lib/Analysis/RetainSummaryManager.cpp",
   "src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountChecker.cpp",
   "src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountDiagnostics.cpp"
  ],
  "witness": "src/clang/lib/ARCMigrate/ObjCMT.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Analysis/RetainSummaryManager.h",
  "line": 30,
  "column": 17
 },
 "symbol": null,
 "message": "expected namespace name",
 "entities": [
  {
   "name": null,
   "kind": null,
   "key": "10eb607288490b3523eb61336d2eacb0c36d045726645809ea855811ef39e716",
   "role": "subject",
   "side": "unknown",
   "owned": null
  },
  {
   "name": "clang::ast_matchers::internal::TypeMatcherhasElementTypeGetter",
   "kind": "class_template",
   "key": "0e3ec9d5cc9846f945d93b4375f6727433d2510f11f40af6090fc28110372535",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::hasElementType",
   "kind": "variable",
   "key": "247df5c6f6f8e869bb77fc2b368fb9670abeeba6bd0d498a1163ebe51f137f2c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::hasElementTypeLoc",
   "kind": "variable",
   "key": "a88ee3f83dfa7b063ed564043029ccba905231393d893ef88ed29ed0a8797465",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::internal::TypeLocMatcherhasElementTypeGetter",
   "kind": "class_template",
   "key": "da65e516523cee43f9980ca6e793e21d27412268c7c6f9b3e8c7c82c808ff308",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "2cbaae17e83be26a685cebf905f12d528e0d8f6b687e5847ceba3aeba410c9a4",
 "tried": [
  {
   "spelling": "clang",
   "refuted_by": [
    "parse_expected_namespace_name"
   ],
   "readers": {
    "count": 4,
    "first": [
     "src/clang/lib/ARCMigrate/ObjCMT.cpp",
     "src/clang/lib/Analysis/RetainSummaryManager.cpp",
     "src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountChecker.cpp",
     "src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountDiagnostics.cpp"
    ]
   }
  }
 ],
 "resolutions": [],
 "step": "none, a gap of the tool (spelling)"
}
```

```cpp
    28  #include <optional>
    29  
>   30  using namespace clang;
    31  
    32  namespace clang {
```

### 10. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:836`

```json
{
 "id": "2ed16ab8b2e55249",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 836,
  "column": 15
 },
 "read_by": 530,
 "texts": [
  {
   "entity": "clang::AddrLabelExpr",
   "text": "AddrLabelExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::AddrLabelExpr",
   "text": "AddrLabelExpr",
   "edit": false,
   "readers": 529
  },
  {
   "entity": "clang::AddrLabelExpr",
   "text": "::llvm::AddrLabelExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::AddrLabelExpr",
   "text": "::llvm::AddrLabelExpr",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::AddrLabelExpr",
   "text": "::llvm::AddrLabelExpr",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::AddrLabelExpr needs `::llvm::AddrLabelExpr`; clang::AddrLabelExpr needs `AddrLabelExpr`; clang::AddrLabelExpr stays `AddrLabelExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::AddrLabelExpr",
   "kind": "class",
   "key": "4390dd3c015f721810433deb284f6b7177dc156e28c4226acdd409ab8d877e5c",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "c30f9925af2d5b3217850be8addfe9b13284f106d837a87c9e20b545aacb9ceb",
 "tried": [
  {
   "spelling": "AddrLabelExpr",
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
   "line": "stay clang::AddrLabelExpr",
   "command": null,
   "effect": "clang::AddrLabelExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   834  #  define ADDRLABELEXPR(Type, Base) EXPR(Type, Base)
   835  #endif
>  836  ADDRLABELEXPR(AddrLabelExpr, Expr)
   837  #undef ADDRLABELEXPR
   838  
```

### 11. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:830`

```json
{
 "id": "34ec30367745a315",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 830,
  "column": 20
 },
 "read_by": 443,
 "texts": [
  {
   "entity": "clang::ArrayInitIndexExpr",
   "text": "ArrayInitIndexExpr",
   "edit": false,
   "readers": 443
  },
  {
   "entity": "clang::ArrayInitIndexExpr",
   "text": "::llvm::ArrayInitIndexExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitIndexExpr needs `::llvm::ArrayInitIndexExpr`; clang::ArrayInitIndexExpr stays `ArrayInitIndexExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::ArrayInitIndexExpr",
   "kind": "class",
   "key": "219c09b32c857ad45072c61578dce0bb13ced4acf1a8e3d84ce47eae2a78f966",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "a5deb8269cd0352f62dfe7a6e9f0dca2e6eb83e12b4c9c205805133eb65ff703",
 "tried": [
  {
   "spelling": "ArrayInitIndexExpr",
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
   "line": "stay clang::ArrayInitIndexExpr",
   "command": null,
   "effect": "clang::ArrayInitIndexExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   828  #  define ARRAYINITINDEXEXPR(Type, Base) EXPR(Type, Base)
   829  #endif
>  830  ARRAYINITINDEXEXPR(ArrayInitIndexExpr, Expr)
   831  #undef ARRAYINITINDEXEXPR
   832  
```

### 12. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:824`

```json
{
 "id": "fd437c1c46cbbb60",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 824,
  "column": 19
 },
 "read_by": 444,
 "texts": [
  {
   "entity": "clang::ArrayInitLoopExpr",
   "text": "ArrayInitLoopExpr",
   "edit": false,
   "readers": 444
  },
  {
   "entity": "clang::ArrayInitLoopExpr",
   "text": "::llvm::ArrayInitLoopExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitLoopExpr needs `::llvm::ArrayInitLoopExpr`; clang::ArrayInitLoopExpr stays `ArrayInitLoopExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::ArrayInitLoopExpr",
   "kind": "class",
   "key": "daa2548882a696c6f77e1d4ea8b38351066fab7492a1e8b4939d6a5c4cf5c02f",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "95a0b80f618d1f8f8370cc19b8b21af840706be03e384066629627700f3b29d7",
 "tried": [
  {
   "spelling": "ArrayInitLoopExpr",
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
   "line": "stay clang::ArrayInitLoopExpr",
   "command": null,
   "effect": "clang::ArrayInitLoopExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   822  #  define ARRAYINITLOOPEXPR(Type, Base) EXPR(Type, Base)
   823  #endif
>  824  ARRAYINITLOOPEXPR(ArrayInitLoopExpr, Expr)
   825  #undef ARRAYINITLOOPEXPR
   826  
```

### 13. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:818`

```json
{
 "id": "bcc6c2f871f26a57",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 818,
  "column": 18
 },
 "read_by": 444,
 "texts": [
  {
   "entity": "clang::ArraySectionExpr",
   "text": "ArraySectionExpr",
   "edit": false,
   "readers": 444
  },
  {
   "entity": "clang::ArraySectionExpr",
   "text": "::llvm::ArraySectionExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySectionExpr needs `::llvm::ArraySectionExpr`; clang::ArraySectionExpr stays `ArraySectionExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::ArraySectionExpr",
   "kind": "class",
   "key": "90f1e6ab5a0b1374b1157db869ccee153c91555d5bea4121ec7d3576a6c8e43e",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "b936bbc616099fc6466e62de4c1b7efac6cbab76b0abd0a574c0ce3f1f3a6ebd",
 "tried": [
  {
   "spelling": "ArraySectionExpr",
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
   "line": "stay clang::ArraySectionExpr",
   "command": null,
   "effect": "clang::ArraySectionExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   816  #  define ARRAYSECTIONEXPR(Type, Base) EXPR(Type, Base)
   817  #endif
>  818  ARRAYSECTIONEXPR(ArraySectionExpr, Expr)
   819  #undef ARRAYSECTIONEXPR
   820  
```

### 14. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:812`

```json
{
 "id": "f6a579a1a32a0495",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 812,
  "column": 20
 },
 "read_by": 512,
 "texts": [
  {
   "entity": "clang::ArraySubscriptExpr",
   "text": "ArraySubscriptExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::ArraySubscriptExpr",
   "text": "ArraySubscriptExpr",
   "edit": false,
   "readers": 511
  },
  {
   "entity": "clang::ArraySubscriptExpr",
   "text": "::llvm::ArraySubscriptExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::ArraySubscriptExpr",
   "text": "::llvm::ArraySubscriptExpr",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::ArraySubscriptExpr",
   "text": "::llvm::ArraySubscriptExpr",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySubscriptExpr needs `::llvm::ArraySubscriptExpr`; clang::ArraySubscriptExpr needs `ArraySubscriptExpr`; clang::ArraySubscriptExpr stays `ArraySubscriptExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::ArraySubscriptExpr",
   "kind": "class",
   "key": "bb826bca74b17f2cd857e81eeb0f0eec610db307d9acc21c486f619543346976",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "4649709d1718b03c468d5a0f4dc57d5394b6111274f380d3985468c3ba7756b5",
 "tried": [
  {
   "spelling": "ArraySubscriptExpr",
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
   "line": "stay clang::ArraySubscriptExpr",
   "command": null,
   "effect": "clang::ArraySubscriptExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   810  #  define ARRAYSUBSCRIPTEXPR(Type, Base) EXPR(Type, Base)
   811  #endif
>  812  ARRAYSUBSCRIPTEXPR(ArraySubscriptExpr, Expr)
   813  #undef ARRAYSUBSCRIPTEXPR
   814  
```

### 15. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:806`

```json
{
 "id": "ba9b1b4819baa8b1",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 806,
  "column": 20
 },
 "read_by": 444,
 "texts": [
  {
   "entity": "clang::ArrayTypeTraitExpr",
   "text": "ArrayTypeTraitExpr",
   "edit": false,
   "readers": 444
  },
  {
   "entity": "clang::ArrayTypeTraitExpr",
   "text": "::llvm::ArrayTypeTraitExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayTypeTraitExpr needs `::llvm::ArrayTypeTraitExpr`; clang::ArrayTypeTraitExpr stays `ArrayTypeTraitExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::ArrayTypeTraitExpr",
   "kind": "class",
   "key": "d45254c9ff8128ec96b13622f18a585bc7ecf0a629b8dc865b24b16d0ea42fe7",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "378ecac8b9080eeae672eddb9c09e7c800c6ec04ece349998303fd98662dcdb2",
 "tried": [
  {
   "spelling": "ArrayTypeTraitExpr",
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
   "line": "stay clang::ArrayTypeTraitExpr",
   "command": null,
   "effect": "clang::ArrayTypeTraitExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   804  #  define ARRAYTYPETRAITEXPR(Type, Base) EXPR(Type, Base)
   805  #endif
>  806  ARRAYTYPETRAITEXPR(ArrayTypeTraitExpr, Expr)
   807  #undef ARRAYTYPETRAITEXPR
   808  
```

### 16. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:800`

```json
{
 "id": "b68f4b8317dc41ef",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 800,
  "column": 12
 },
 "read_by": 444,
 "texts": [
  {
   "entity": "clang::AsTypeExpr",
   "text": "AsTypeExpr",
   "edit": false,
   "readers": 444
  },
  {
   "entity": "clang::AsTypeExpr",
   "text": "::llvm::AsTypeExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::AsTypeExpr needs `::llvm::AsTypeExpr`; clang::AsTypeExpr stays `AsTypeExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::AsTypeExpr",
   "kind": "class",
   "key": "df3ef70ab9de1d73039accacf8b3d23ebd75ac9e42f1d5f9019282b46fdb36eb",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "0a927e86cc65742511f5687d251ce706eec944ec82c4c7b9a5a72fa0b54f46d9",
 "tried": [
  {
   "spelling": "AsTypeExpr",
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
   "line": "stay clang::AsTypeExpr",
   "command": null,
   "effect": "clang::AsTypeExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   798  #  define ASTYPEEXPR(Type, Base) EXPR(Type, Base)
   799  #endif
>  800  ASTYPEEXPR(AsTypeExpr, Expr)
   801  #undef ASTYPEEXPR
   802  
```

### 17. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:794`

```json
{
 "id": "8a1ef049c4346190",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 794,
  "column": 12
 },
 "read_by": 512,
 "texts": [
  {
   "entity": "clang::AtomicExpr",
   "text": "AtomicExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::AtomicExpr",
   "text": "AtomicExpr",
   "edit": false,
   "readers": 511
  },
  {
   "entity": "clang::AtomicExpr",
   "text": "::llvm::AtomicExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::AtomicExpr",
   "text": "::llvm::AtomicExpr",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::AtomicExpr",
   "text": "::llvm::AtomicExpr",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::AtomicExpr needs `::llvm::AtomicExpr`; clang::AtomicExpr needs `AtomicExpr`; clang::AtomicExpr stays `AtomicExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::AtomicExpr",
   "kind": "class",
   "key": "c24cf568ca6abca8e0ecd5d09492be63a4ac4155e2bcb7e63f96e2f7771ec64a",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "8be8c01d88c4710dff945b8a8fa47b88cfaaed391b0d4e5acf1e306e46f0b9ce",
 "tried": [
  {
   "spelling": "AtomicExpr",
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
   "line": "stay clang::AtomicExpr",
   "command": null,
   "effect": "clang::AtomicExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   792  #  define ATOMICEXPR(Type, Base) EXPR(Type, Base)
   793  #endif
>  794  ATOMICEXPR(AtomicExpr, Expr)
   795  #undef ATOMICEXPR
   796  
```

### 18. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:866`

```json
{
 "id": "6dbf4e7c05e0b725",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 866,
  "column": 16
 },
 "read_by": 511,
 "texts": [
  {
   "entity": "clang::AttributedStmt",
   "text": "AttributedStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::AttributedStmt",
   "text": "AttributedStmt",
   "edit": false,
   "readers": 510
  },
  {
   "entity": "clang::AttributedStmt",
   "text": "::llvm::AttributedStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::AttributedStmt",
   "text": "::llvm::AttributedStmt",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::AttributedStmt",
   "text": "::llvm::AttributedStmt",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::AttributedStmt needs `::llvm::AttributedStmt`; clang::AttributedStmt needs `AttributedStmt`; clang::AttributedStmt stays `AttributedStmt`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::AttributedStmt",
   "kind": "class",
   "key": "32a9a6be24becae68512f70ccc8458cb8ac83a797a162e0552485c75d4e2e80f",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "74f671839262ceeaebc88fe8d83adffc192dc7e92aba38498c7d6f152a538fa4",
 "tried": [
  {
   "spelling": "AttributedStmt",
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
   "line": "stay clang::AttributedStmt",
   "command": null,
   "effect": "clang::AttributedStmt does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   864  #  define ATTRIBUTEDSTMT(Type, Base) VALUESTMT(Type, Base)
   865  #endif
>  866  ATTRIBUTEDSTMT(AttributedStmt, ValueStmt)
   867  #undef ATTRIBUTEDSTMT
   868  
```

### 19. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:852`

```json
{
 "id": "31a632212117b522",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 852,
  "column": 27
 },
 "read_by": 444,
 "texts": [
  {
   "entity": "clang::BinaryConditionalOperator",
   "text": "BinaryConditionalOperator",
   "edit": false,
   "readers": 444
  },
  {
   "entity": "clang::BinaryConditionalOperator",
   "text": "::llvm::BinaryConditionalOperator",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryConditionalOperator needs `::llvm::BinaryConditionalOperator`; clang::BinaryConditionalOperator stays `BinaryConditionalOperator`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::BinaryConditionalOperator",
   "kind": "class",
   "key": "14d4c8186a457e03a42cea454c4fa6e12becac9706de181defa72d7e014fb304",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "105b1f791caa0d6763fdabcafcf295e4c28d42ac8e85f145d2a1f7d4f3f0df63",
 "tried": [
  {
   "spelling": "BinaryConditionalOperator",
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
   "line": "stay clang::BinaryConditionalOperator",
   "command": null,
   "effect": "clang::BinaryConditionalOperator does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   850  #  define BINARYCONDITIONALOPERATOR(Type, Base) ABSTRACTCONDITIONALOPERATOR(Type, Base)
   851  #endif
>  852  BINARYCONDITIONALOPERATOR(BinaryConditionalOperator, AbstractConditionalOperator)
   853  #undef BINARYCONDITIONALOPERATOR
   854  
```

### 20. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:774`

```json
{
 "id": "85528f6abf3ffc3a",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 774,
  "column": 11
 },
 "read_by": 444,
 "texts": [
  {
   "entity": "clang::BlockExpr",
   "text": "BlockExpr",
   "edit": false,
   "readers": 444
  },
  {
   "entity": "clang::BlockExpr",
   "text": "::llvm::BlockExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::BlockExpr needs `::llvm::BlockExpr`; clang::BlockExpr stays `BlockExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::BlockExpr",
   "kind": "class",
   "key": "a333ef0275d5bdada5dac7ef6789524cda348efc48ebdf8d5bfd6cc6d073dcc2",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "e7030a1fd707e3c23890d000776f76b84950605d43719b2ef8e60e8ccbf4ca1b",
 "tried": [
  {
   "spelling": "BlockExpr",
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
   "line": "stay clang::BlockExpr",
   "command": null,
   "effect": "clang::BlockExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   772  #  define BLOCKEXPR(Type, Base) EXPR(Type, Base)
   773  #endif
>  774  BLOCKEXPR(BlockExpr, Expr)
   775  #undef BLOCKEXPR
   776  
```

### 21. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:1580`

```json
{
 "id": "1e8c17cb6993d131",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 1580,
  "column": 11
 },
 "read_by": 511,
 "texts": [
  {
   "entity": "clang::BreakStmt",
   "text": "BreakStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::BreakStmt",
   "text": "BreakStmt",
   "edit": false,
   "readers": 510
  },
  {
   "entity": "clang::BreakStmt",
   "text": "::llvm::BreakStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::BreakStmt",
   "text": "::llvm::BreakStmt",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::BreakStmt",
   "text": "::llvm::BreakStmt",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::BreakStmt needs `::llvm::BreakStmt`; clang::BreakStmt needs `BreakStmt`; clang::BreakStmt stays `BreakStmt`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::BreakStmt",
   "kind": "class",
   "key": "a108583d6633dcaeeebb41706213606f3c5004a30ca19f119e0e788e6ed66fb7",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "31db34d5c83be0644f90e3ac4d085434f402b43c39bdf83173154346788d6867",
 "tried": [
  {
   "spelling": "BreakStmt",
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
   "line": "stay clang::BreakStmt",
   "command": null,
   "effect": "clang::BreakStmt does not move",
   "workaround": true
  }
 ]
}
```

```cpp
  1578  #  define BREAKSTMT(Type, Base) STMT(Type, Base)
  1579  #endif
> 1580  BREAKSTMT(BreakStmt, Stmt)
  1581  #undef BREAKSTMT
  1582  
```

### 22. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:588`

```json
{
 "id": "54959d7fb1253517",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 588,
  "column": 20
 },
 "read_by": 324,
 "texts": [
  {
   "entity": "clang::BuiltinBitCastExpr",
   "text": "BuiltinBitCastExpr",
   "edit": false,
   "readers": 324
  },
  {
   "entity": "clang::BuiltinBitCastExpr",
   "text": "::llvm::BuiltinBitCastExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::BuiltinBitCastExpr needs `::llvm::BuiltinBitCastExpr`; clang::BuiltinBitCastExpr stays `BuiltinBitCastExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::BuiltinBitCastExpr",
   "kind": "class",
   "key": "cc6219a92c6b07eba928d79cbaccf3f8341a30ba9b6d9dde4b51e3e2249082a5",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "7df12889325c93fb571b0760e7392ecc62c47fed3f48a011eaa258408d919faf",
 "tried": [
  {
   "spelling": "BuiltinBitCastExpr",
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
   "line": "stay clang::BuiltinBitCastExpr",
   "command": null,
   "effect": "clang::BuiltinBitCastExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   586  #  define BUILTINBITCASTEXPR(Type, Base) EXPLICITCASTEXPR(Type, Base)
   587  #endif
>  588  BUILTINBITCASTEXPR(BuiltinBitCastExpr, ExplicitCastExpr)
   589  #undef BUILTINBITCASTEXPR
   590  
```

### 23. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:582`

```json
{
 "id": "33fa06d6510c6ab4",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 582,
  "column": 16
 },
 "read_by": 443,
 "texts": [
  {
   "entity": "clang::CStyleCastExpr",
   "text": "CStyleCastExpr",
   "edit": false,
   "readers": 443
  },
  {
   "entity": "clang::CStyleCastExpr",
   "text": "::llvm::CStyleCastExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::CStyleCastExpr needs `::llvm::CStyleCastExpr`; clang::CStyleCastExpr stays `CStyleCastExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::CStyleCastExpr",
   "kind": "class",
   "key": "9adb10997ddd6adfc22c284c593af3c6ca539f4eb80f8d0f277d9a09b5799958",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "70c839f753b26f16b1eec3c90976ca671179b5f58d87541212d9b66d4f0d4f72",
 "tried": [
  {
   "spelling": "CStyleCastExpr",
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
   "line": "stay clang::CStyleCastExpr",
   "command": null,
   "effect": "clang::CStyleCastExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   580  #  define CSTYLECASTEXPR(Type, Base) EXPLICITCASTEXPR(Type, Base)
   581  #endif
>  582  CSTYLECASTEXPR(CStyleCastExpr, ExplicitCastExpr)
   583  #undef CSTYLECASTEXPR
   584  
```

### 24. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:624`

```json
{
 "id": "68bbfe05488c4569",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 624,
  "column": 20
 },
 "read_by": 324,
 "texts": [
  {
   "entity": "clang::CUDAKernelCallExpr",
   "text": "CUDAKernelCallExpr",
   "edit": false,
   "readers": 324
  },
  {
   "entity": "clang::CUDAKernelCallExpr",
   "text": "::llvm::CUDAKernelCallExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::CUDAKernelCallExpr needs `::llvm::CUDAKernelCallExpr`; clang::CUDAKernelCallExpr stays `CUDAKernelCallExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::CUDAKernelCallExpr",
   "kind": "class",
   "key": "d0d5f6d9deb721e88a3ad125e0770a11857307dfb98adddb720d288a06ea60ed",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "08a9eaefc63c6c036213e54f1407810effee53284a31faf2bfea68ebd5ba0f11",
 "tried": [
  {
   "spelling": "CUDAKernelCallExpr",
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
   "line": "stay clang::CUDAKernelCallExpr",
   "command": null,
   "effect": "clang::CUDAKernelCallExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   622  #  define CUDAKERNELCALLEXPR(Type, Base) CALLEXPR(Type, Base)
   623  #endif
>  624  CUDAKERNELCALLEXPR(CUDAKernelCallExpr, CallExpr)
   625  #undef CUDAKERNELCALLEXPR
   626  
```

### 25. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:566`

```json
{
 "id": "4acd8c15432342de",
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
  "file": "build/tools/clang/include/clang/AST/StmtNodes.inc",
  "line": 566,
  "column": 22
 },
 "read_by": 324,
 "texts": [
  {
   "entity": "clang::CXXAddrspaceCastExpr",
   "text": "CXXAddrspaceCastExpr",
   "edit": false,
   "readers": 324
  },
  {
   "entity": "clang::CXXAddrspaceCastExpr",
   "text": "::llvm::CXXAddrspaceCastExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXAddrspaceCastExpr needs `::llvm::CXXAddrspaceCastExpr`; clang::CXXAddrspaceCastExpr stays `CXXAddrspaceCastExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::CXXAddrspaceCastExpr",
   "kind": "class",
   "key": "9e95e5207baea012b8369ad2a1667bee4d1428027868818f6fd1ece0dcd15e3a",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "635d558ca6605708df03224e4860cfa02d9e2d5b810bb1d855c18696c4e52c89",
 "tried": [
  {
   "spelling": "CXXAddrspaceCastExpr",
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
   "line": "stay clang::CXXAddrspaceCastExpr",
   "command": null,
   "effect": "clang::CXXAddrspaceCastExpr does not move",
   "workaround": true
  }
 ]
}
```

```cpp
   564  #  define CXXADDRSPACECASTEXPR(Type, Base) CXXNAMEDCASTEXPR(Type, Base)
   565  #endif
>  566  CXXADDRSPACECASTEXPR(CXXAddrspaceCastExpr, CXXNamedCastExpr)
   567  #undef CXXADDRSPACECASTEXPR
   568  
```

## 7. The 15 most frequent first errors

different texts 4

| Images | First error | Its most frequent place | Images there | The line in the source | The line in the image | One reader |
|---|---|---|---|---|---|---|
| 624 | expected namespace name | `src/clang/lib/AST/ExprConstShared.h:24` | 5 | `using namespace clang;` | `using namespace clang;` | `src/clang/lib/AST/ExprConstant.cpp` |
| 116 | no member named 'clang' in the global namespace | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410` | 116 | `extern const ::clang::ast_matchers::internal::                               \` | `extern const ::clang::ast_matchers::internal::                               \` | `src/clang/lib/ASTMatchers/ASTMatchFinder.cpp` |
| 1 | use of undeclared identifier 'clang' | `src/clang/unittests/Driver/MultilibTest.cpp:23` | 1 | `using namespace clang::driver;` | `using namespace clang::driver;` | `src/clang/unittests/Driver/MultilibTest.cpp` |
| 1 | reference to 'Diagnostic' is ambiguous | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp:46` | 1 | `static Diagnostic makeDiagnostic(StringRef DiagnosticName,` | `static Diagnostic makeDiagnostic(StringRef DiagnosticName,` | `src/clang/unittests/Tooling/DiagnosticsYamlTest.cpp` |

first errors by file of their place: `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h` 116, `src/clang/lib/AST/ExprConstShared.h` 5, `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h` 5, `src/clang/include/clang/Analysis/RetainSummaryManager.h` 4, `src/clang/lib/Frontend/DependencyFile.cpp` 1, `src/clang/lib/Rewrite/RewriteRope.cpp` 1, `src/clang/lib/StaticAnalyzer/Checkers/PthreadLockChecker.cpp` 1, `src/clang/lib/Serialization/PCHContainerOperations.cpp` 1, `src/clang/lib/Sema/SemaTemplateInstantiate.cpp` 1, `src/clang/lib/StaticAnalyzer/Checkers/MoveChecker.cpp` 1, `src/clang/unittests/Frontend/FrontendActionTest.cpp` 1, `src/clang/lib/StaticAnalyzer/Checkers/NullabilityChecker.cpp` 1

## 8. `clang::subsumes`, SemaConcept.h:277

items at SemaConcept.h or that name `subsumes`: 0

refutations that name it: 0, by reason {}
