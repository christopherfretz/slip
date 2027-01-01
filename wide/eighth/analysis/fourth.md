judgment file `site-ladders-9223372036854775808.json`; images not parsed 0, with a first error 0; list `conflicts.json`, 1641 items

## 1. W1: a qualified name in a macro argument


forward declaration with a nested name: 0 images by first error

a paste that makes no token: 0 images by first error

`place_read_two_ways`: 0 items, roots 0, by file {}


## 2. W2: a directive or qualifier that names `clang`


expected namespace name: 0 images by first error

undeclared identifier 'clang': 0 images by first error

any other first error that names 'clang' alone: 0 images by first error

## 3. W3: the judgment over time

judgment from minute 50.4 to 95.7, 271 samples

| Minute of the judgment | Workers, mean | Workers, most | Largest worker, GiB | All processes, GiB |
|---|---|---|---|---|
| 0 to 2 | 36.7 | 38 | 2.5 | 49.5 |
| 2 to 4 | 37.9 | 41 | 3.2 | 55.9 |
| 4 to 6 | 35.2 | 36 | 2.9 | 52.6 |
| 6 to 8 | 38.3 | 40 | 3.0 | 54.3 |
| 8 to 10 | 39.2 | 43 | 2.6 | 51.8 |
| 10 to 12 | 39.8 | 41 | 2.9 | 54.5 |
| 12 to 14 | 41.0 | 44 | 3.3 | 51.7 |
| 14 to 16 | 40.3 | 44 | 3.0 | 53.9 |
| 16 to 18 | 42.8 | 45 | 3.3 | 53.3 |
| 18 to 20 | 43.0 | 45 | 3.2 | 55.7 |
| 20 to 22 | 38.7 | 40 | 3.2 | 49.9 |
| 22 to 24 | 42.8 | 46 | 2.8 | 53.3 |
| 24 to 26 | 41.8 | 44 | 2.6 | 51.2 |
| 26 to 28 | 43.4 | 45 | 2.6 | 55.6 |
| 28 to 30 | 41.9 | 45 | 2.5 | 51.7 |
| 30 to 32 | 41.7 | 45 | 2.9 | 53.9 |
| 32 to 34 | 40.7 | 43 | 2.8 | 54.4 |
| 34 to 36 | 40.9 | 43 | 2.8 | 53.2 |
| 36 to 38 | 43.2 | 46 | 2.7 | 54.5 |
| 38 to 40 | 43.6 | 46 | 2.5 | 51.6 |
| 40 to 42 | 44.2 | 46 | 3.0 | 50.5 |
| 42 to 44 | 32.3 | 39 | 3.0 | 53.1 |
| 44 to 46 | 5.8 | 15 | 2.5 | 32.7 |

workers mean 39.4, most 46; largest worker (its own high-water mark) 3.3 GiB; all processes 55.9 GiB
peak of one worker by the log: least 0.1, middle 1.6, most 3.3 GiB (1242 jobs)

## 4. W4: the list of the judgment beside the final list

| | judgment 1 | final |
|---|---|---|
| items | 1641 | 1641 |
| roots | 1641 | 1641 |
| conflicts | 0 | 0 |
| gaps | 1641 | 1641 |
| classes | `{"spelling": 0, "collision/declaration": 0, "collision/binding": 0, "proof": 1641, "unattributed": 0}` | `{"spelling": 0, "collision/declaration": 0, "collision/binding": 0, "proof": 1641, "unattributed": 0}` |
| readers | `{"total": 1242, "accepted": 906, "not_parsed": 0, "refused": 336, "no_verdict": 0}` | `{"total": 1242, "accepted": 906, "not_parsed": 0, "refused": 336, "no_verdict": 0}` |

ids only in the judgment's list 0, only in the final one 0
- `conflicts.judgment-1.json`: 5501075 bytes
- `conflicts.judgment-1.txt`: 1253839 bytes
- `conflicts.json`: 5501135 bytes
- `conflicts.txt`: 1253909 bytes

## 5. The renamed names in the list

- `StringLiteral` (ten): in the text of 1 items, subject of 0, conflicts 0

```json
{
 "id": "2e1e9388fb68750e",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 89,
  "first": [
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ObjCMT.cpp",
   "src/clang/lib/ARCMigrate/Transforms.cpp"
  ],
  "witness": "src/clang/unittests/Interpreter/IncrementalProcessingTest.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
  "line": 2987,
  "column": 1
 },
 "symbol": null,
 "message": "Changed: clang::RecursiveASTVisitor::TraverseStringLiteral(clang::StringLiteral_clang *, llvm::SmallVectorImpl<llvm::PointerIntPair<clang::Stmt *, 1, bool>> *)",
 "entities": [
  {
   "name": "clang::RecursiveASTVisitor",
   "kind": "class_template",
   "key": "955a86cc105bff99306f979d36ac966c868762cc6fa57db0edbb4f682560532b",
   "role": "enclosing",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateBegin",
   "kind": "function_template",
   "key": "7c22ec2dd04f7d7323c0e0a89133dd6b49889cf5f491e36b8c28a52bbc262ed9",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "7e81b9b85f88a08579d67152b435c9955dd61e0274b09402c67600132f49d8a0",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "bcb2eafd8dedca8b9ccdbdc219fd90137eec54db494435e94d5bfe68a72ad7c6",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateEnd",
   "kind": "function_template",
   "key": "f25f3d7bafe620c537462573ec1f3250248c2110b2ba634f32362dca6ac8012d",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 2,
 "evidence": "805fdf893baae380eb39c3a9663c342336c744a6fc6310bf53e05f14871caae8",
 "tried": [],
 "resolutions": [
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

- `Type` (ten): in the text of 0 items, subject of 0, conflicts 0
- `ArrayType` (ten): in the text of 0 items, subject of 0, conflicts 0
- `FunctionType` (ten): in the text of 0 items, subject of 0, conflicts 0
- `PointerType` (ten): in the text of 0 items, subject of 0, conflicts 0
- `VectorType` (ten): in the text of 0 items, subject of 0, conflicts 0
- `BinaryOperator` (ten): in the text of 1 items, subject of 0, conflicts 0

```json
{
 "id": "386225a97a600b96",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 89,
  "first": [
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ObjCMT.cpp",
   "src/clang/lib/ARCMigrate/Transforms.cpp"
  ],
  "witness": "src/clang/unittests/Interpreter/IncrementalProcessingTest.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
  "line": 2915,
  "column": 1
 },
 "symbol": null,
 "message": "Changed: clang::RecursiveASTVisitor::TraverseBinaryOperator(clang::BinaryOperator_clang *, llvm::SmallVectorImpl<llvm::PointerIntPair<clang::Stmt *, 1, bool>> *)",
 "entities": [
  {
   "name": "clang::RecursiveASTVisitor",
   "kind": "class_template",
   "key": "955a86cc105bff99306f979d36ac966c868762cc6fa57db0edbb4f682560532b",
   "role": "enclosing",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateBegin",
   "kind": "function_template",
   "key": "7c22ec2dd04f7d7323c0e0a89133dd6b49889cf5f491e36b8c28a52bbc262ed9",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "7e81b9b85f88a08579d67152b435c9955dd61e0274b09402c67600132f49d8a0",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "bcb2eafd8dedca8b9ccdbdc219fd90137eec54db494435e94d5bfe68a72ad7c6",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateEnd",
   "kind": "function_template",
   "key": "f25f3d7bafe620c537462573ec1f3250248c2110b2ba634f32362dca6ac8012d",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 2,
 "evidence": "5e5140508dba047b10e660cf65597380fa35e0334a38c290abf7121ee6779b9b",
 "tried": [],
 "resolutions": [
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

- `UnaryOperator` (ten): in the text of 1 items, subject of 0, conflicts 0

```json
{
 "id": "baec5a244552bf60",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 89,
  "first": [
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ObjCMT.cpp",
   "src/clang/lib/ARCMigrate/Transforms.cpp"
  ],
  "witness": "src/clang/unittests/Interpreter/IncrementalProcessingTest.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
  "line": 2914,
  "column": 1
 },
 "symbol": null,
 "message": "Changed: clang::RecursiveASTVisitor::TraverseUnaryOperator(clang::UnaryOperator_clang *, llvm::SmallVectorImpl<llvm::PointerIntPair<clang::Stmt *, 1, bool>> *)",
 "entities": [
  {
   "name": "clang::RecursiveASTVisitor",
   "kind": "class_template",
   "key": "955a86cc105bff99306f979d36ac966c868762cc6fa57db0edbb4f682560532b",
   "role": "enclosing",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateBegin",
   "kind": "function_template",
   "key": "7c22ec2dd04f7d7323c0e0a89133dd6b49889cf5f491e36b8c28a52bbc262ed9",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "7e81b9b85f88a08579d67152b435c9955dd61e0274b09402c67600132f49d8a0",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "bcb2eafd8dedca8b9ccdbdc219fd90137eec54db494435e94d5bfe68a72ad7c6",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateEnd",
   "kind": "function_template",
   "key": "f25f3d7bafe620c537462573ec1f3250248c2110b2ba634f32362dca6ac8012d",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 2,
 "evidence": "42f4738f5af48efa1b28190eeb173d321434a3c045184a5dbc24d4d2788aaea5",
 "tried": [],
 "resolutions": [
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

- `ConstantExpr` (ten): in the text of 1 items, subject of 0, conflicts 0

```json
{
 "id": "c4df9c93c9ac315b",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 89,
  "first": [
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp",
   "src/clang/lib/ARCMigrate/ObjCMT.cpp",
   "src/clang/lib/ARCMigrate/Transforms.cpp"
  ],
  "witness": "src/clang/unittests/Interpreter/IncrementalProcessingTest.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/AST/RecursiveASTVisitor.h",
  "line": 2468,
  "column": 1
 },
 "symbol": null,
 "message": "Changed: clang::RecursiveASTVisitor::TraverseConstantExpr(clang::ConstantExpr_clang *, llvm::SmallVectorImpl<llvm::PointerIntPair<clang::Stmt *, 1, bool>> *)",
 "entities": [
  {
   "name": "clang::RecursiveASTVisitor",
   "kind": "class_template",
   "key": "955a86cc105bff99306f979d36ac966c868762cc6fa57db0edbb4f682560532b",
   "role": "enclosing",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateBegin",
   "kind": "function_template",
   "key": "7c22ec2dd04f7d7323c0e0a89133dd6b49889cf5f491e36b8c28a52bbc262ed9",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "7e81b9b85f88a08579d67152b435c9955dd61e0274b09402c67600132f49d8a0",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "bcb2eafd8dedca8b9ccdbdc219fd90137eec54db494435e94d5bfe68a72ad7c6",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::atTemplateEnd",
   "kind": "function_template",
   "key": "f25f3d7bafe620c537462573ec1f3250248c2110b2ba634f32362dca6ac8012d",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 2,
 "evidence": "b9ba25f2e8fcecda7370a23b00e710be6cd37594b2552e922c4f2cec2a227d45",
 "tried": [],
 "resolutions": [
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

- `Value` (ten): in the text of 2 items, subject of 0, conflicts 0

```json
{
 "id": "46de8031f05227a5",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 6,
  "first": [
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/lib/CodeGen/BackendUtil.cpp",
   "src/clang/lib/Interpreter/Interpreter.cpp",
   "src/clang/tools/clang-repl/ClangRepl.cpp",
   "src/clang/tools/driver/cc1_main.cpp"
  ],
  "witness": "src/clang/unittests/Interpreter/ExceptionTests/InterpreterExceptionTest.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/IR/ValueMap.h",
  "line": 287,
  "column": 16
 },
 "symbol": null,
 "message": "Changed: llvm::ValueMapCallbackVH::allUsesReplacedWith(llvm::Value *)",
 "entities": [
  {
   "name": "llvm::ValueMapCallbackVH::allUsesReplacedWith(llvm::Value *)",
   "kind": null,
   "key": "8031261c489a988c1f29e273c94cb1e8292d7c79e9a48546f950674b10406a70",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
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
   "name": "clang::operator<<",
   "kind": "function_template",
   "key": "bcb2eafd8dedca8b9ccdbdc219fd90137eec54db494435e94d5bfe68a72ad7c6",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "34f3104b20fc7ddcd3031fa302f3c27baca44055f562085cc232a04a07ccf5fa",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

- `CallingConv` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `SyncScope` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `format` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `TargetOptions` (eight of the first report): in the text of 1 items, subject of 0, conflicts 0
- `isASCII` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `Module` (eight of the first report): in the text of 2 items, subject of 0, conflicts 0
- `isDigit` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0
- `isHexDigit` (eight of the first report): in the text of 0 items, subject of 0, conflicts 0

`steps.proposed`: 19 lines by first word {'stay': 19}; lines with a renamed name 1: `stay clang::format_clang::(anonymous namespace)::pushTokens`

`steps.next`: 37 lines by first word {'rename': 18, 'stay': 19}; lines with a renamed name 17: `rename clang::format format_clang namespace`; `rename clang::TargetOptions TargetOptions_clang class`; `rename clang::isASCII isASCII_clang function`; `rename clang::Module Module_clang class`; `rename clang::isDigit isDigit_clang function`; `rename clang::isHexDigit isHexDigit_clang function`; `rename clang::StringLiteral StringLiteral_clang class`; `rename clang::Type Type_clang class`; `rename clang::ArrayType ArrayType_clang class`; `rename clang::FunctionType FunctionType_clang class`; `rename clang::PointerType PointerType_clang class`; `rename clang::VectorType VectorType_clang class`; `rename clang::BinaryOperator BinaryOperator_clang class`; `rename clang::UnaryOperator UnaryOperator_clang class`; `rename clang::ConstantExpr ConstantExpr_clang class`; `rename clang::Value Value_clang class`; `stay clang::format_clang::(anonymous namespace)::pushTokens`

## 6. The 25 roots that block most readers

| # | Readers | Later errors | Root | Place |
|---|---|---|---|---|
| 1 | 302 | 0 | proof / Changed: Changed: llvm::PagedVector::MaterializedIterator::friend llvm::operator!=(const llvm::PagedVector::MaterializedIterator &, const llvm::PagedVector::MaterializedIterator &) | `src/llvm/include/llvm/ADT/PagedVector.h:222` |
| 2 | 302 | 0 | proof / Changed: Changed: llvm::PagedVector::clear() | `src/llvm/include/llvm/ADT/PagedVector.h:152` |
| 3 | 300 | 0 | proof / Changed: Changed: template <class...> llvm::Error llvm::createStringError(std::error_code, const char *, const type-parameter-0-0 &...) | `src/llvm/include/llvm/Support/Error.h:1289` |
| 4 | 298 | 0 | proof / DerivedIndeterminate: DerivedIndeterminate: bindings in alias llvm::HashBuilder<llvm::hashbuilder_detail::HashCodeHasher, llvm::endianness::little>::HasAddHashT<const clang::DirectoryEntry *> | `src/llvm/include/llvm/Support/HashBuilder.h:208` |
| 5 | 297 | 0 | proof / Changed: Changed: llvm::DenseMapBase::isPointerIntoBucketsArray(const void *) const | `src/llvm/include/llvm/ADT/DenseMap.h:392` |
| 6 | 297 | 0 | proof / Changed: Changed: llvm::DenseMapBase::makeConstIterator(const type-parameter-0-4 *, const type-parameter-0-4 *, const llvm::DebugEpochBase &, bool) const | `src/llvm/include/llvm/ADT/DenseMap.h:521` |
| 7 | 297 | 0 | proof / Changed: Changed: llvm::DenseMapBase::makeIterator(type-parameter-0-4 *, type-parameter-0-4 *, llvm::DebugEpochBase &, bool) | `src/llvm/include/llvm/ADT/DenseMap.h:511` |
| 8 | 297 | 0 | proof / Changed: Changed: llvm::DenseMapIterator::friend llvm::operator!=(const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &, const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &) | `src/llvm/include/llvm/ADT/DenseMap.h:1303` |
| 9 | 297 | 0 | proof / Changed: Changed: llvm::SmallDenseMap::copyFrom(const llvm::SmallDenseMap<type-parameter-0-0, type-parameter-0-1, IntBits, type-parameter-0-3, type-parameter-0-4> &) | `src/llvm/include/llvm/ADT/DenseMap.h:1070` |
| 10 | 297 | 0 | proof / Changed: Changed: llvm::SmallDenseMap::shrink_and_clear() | `src/llvm/include/llvm/ADT/DenseMap.h:1151` |
| 11 | 297 | 0 | proof / Changed: Changed: template <class, class, class, class, class> bool llvm::operator!=(const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &, const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parame | `src/llvm/include/llvm/ADT/DenseMap.h:751` |
| 12 | 297 | 0 | proof / Changed: Changed: template <class, class, class, class, class> bool llvm::operator==(const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &, const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parame | `src/llvm/include/llvm/ADT/DenseMap.h:731` |
| 13 | 297 | 0 | proof / Changed: Changed: template <class> void llvm::DenseMapBase::insert(type-parameter-1-0, type-parameter-1-0) | `src/llvm/include/llvm/ADT/DenseMap.h:311` |
| 14 | 293 | 0 | proof / Changed: Changed: template <class, class> typename enable_if<std::is_error_code_enum<E>::value \|\| std::is_error_condition_enum<E>::value, bool>::type llvm::operator==(const llvm::ErrorOr<type-parameter-0-0> &, type-parameter-0-1) | `src/llvm/include/llvm/Support/ErrorOr.h:266` |
| 15 | 291 | 0 | proof / Changed: Changed: llvm::StringSet::contains(llvm::StringRef) const | `src/llvm/include/llvm/ADT/StringSet.h:55` |
| 16 | 291 | 0 | proof / Changed: Changed: template <class> llvm::StringSet::StringSet<AllocatorTy>(type-parameter-1-0 &&) | `src/llvm/include/llvm/ADT/StringSet.h:33` |
| 17 | 291 | 0 | proof / Changed: Changed: template <class> void llvm::StringSet::insert(type-parameter-1-0, type-parameter-1-0) | `src/llvm/include/llvm/ADT/StringSet.h:44` |
| 18 | 290 | 0 | proof / Changed: Changed: llvm::MapVector::contains(const type-parameter-0-0 &) const | `src/llvm/include/llvm/ADT/MapVector.h:163` |
| 19 | 290 | 0 | proof / Changed: Changed: llvm::MapVector::erase(const type-parameter-0-0 &) | `src/llvm/include/llvm/ADT/MapVector.h:214` |
| 20 | 290 | 0 | proof / Changed: Changed: llvm::MapVector::erase(typename type-parameter-0-3::iterator) | `src/llvm/include/llvm/ADT/MapVector.h:196` |
| 21 | 290 | 0 | proof / Changed: Changed: llvm::MapVector::find(const type-parameter-0-0 &) | `src/llvm/include/llvm/ADT/MapVector.h:169` |
| 22 | 290 | 0 | proof / Changed: Changed: llvm::MapVector::find(const type-parameter-0-0 &) const | `src/llvm/include/llvm/ADT/MapVector.h:175` |
| 23 | 290 | 0 | proof / Changed: Changed: llvm::MapVector::lookup(const type-parameter-0-0 &) const | `src/llvm/include/llvm/ADT/MapVector.h:114` |
| 24 | 290 | 0 | proof / Changed: Changed: template <class> void llvm::MapVector::remove_if(type-parameter-1-0) | `src/llvm/include/llvm/ADT/MapVector.h:231` |
| 25 | 287 | 0 | proof / Changed: Changed: llvm::format_provider<llvm::iterator_range<type-parameter-0-0>, void>::format(const llvm::iterator_range<type-parameter-0-0> &, llvm::raw_ostream &, llvm::StringRef) | `src/llvm/include/llvm/Support/FormatProviders.h:410` |

### 1. 302 readers, `src/llvm/include/llvm/ADT/PagedVector.h:222`

```json
{
 "id": "e407cd0ce3f35048",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 302,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/WhitespaceManager.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/PagedVector.h",
  "line": 222,
  "column": 23
 },
 "symbol": null,
 "message": "Changed: llvm::PagedVector::MaterializedIterator::friend llvm::operator!=(const llvm::PagedVector::MaterializedIterator &, const llvm::PagedVector::MaterializedIterator &)",
 "entities": [
  {
   "name": "llvm::PagedVector::MaterializedIterator::friend llvm::operator!=(const llvm::PagedVector::MaterializedIterator &, const llvm::PagedVector::MaterializedIterator &)",
   "kind": null,
   "key": "ab84276ff29cb8a2c93f52f5253ae91320a6e14f3feac3d9977ae289aca3ed08",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "87700aadd809eeaac248f828b074c1803e0137a0a32669750b0e8a7fa815cf94",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   220  friend bool operator!=(const MaterializedIterator &LHS,
   221  const MaterializedIterator &RHS) {
>  222  return !(LHS == RHS);
   223  }
   224  
```

### 2. 302 readers, `src/llvm/include/llvm/ADT/PagedVector.h:152`

```json
{
 "id": "bfb2fb1f4aa5e1f7",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 302,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/WhitespaceManager.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/PagedVector.h",
  "line": 152,
  "column": 13
 },
 "symbol": null,
 "message": "Changed: llvm::PagedVector::clear()",
 "entities": [
  {
   "name": "llvm::PagedVector::clear()",
   "kind": null,
   "key": "4d839e253c8da94c337e4c07e4ddf698c09518e445163d10e18114d742932fe1",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "98df3df8163fe19642b9aa2ade7c2f9d1ccc0fd176a78dfa30e4f03b9687e4da",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   150  void clear() {
   151  Size = 0;
>  152  for (T *Page : PageToDataPtrs) {
   153  if (Page == nullptr)
   154  continue;
```

### 3. 300 readers, `src/llvm/include/llvm/Support/Error.h:1289`

```json
{
 "id": "a0c850378e953c98",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 300,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/FormatToken.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/Error.h",
  "line": 1289,
  "column": 45
 },
 "symbol": null,
 "message": "Changed: template <class...> llvm::Error llvm::createStringError(std::error_code, const char *, const type-parameter-0-0 &...)",
 "entities": [
  {
   "name": "template <class...> llvm::Error llvm::createStringError(std::error_code, const char *, const type-parameter-0-0 &...)",
   "kind": null,
   "key": "6034041d7dcd23c4013205d301405577ad87cf897e458f7d59487d9f73cd1f92",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "155197cf94e1202f71a238c5e008183d7529b580c9fc69467d792cc80d5b0ba1",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
  1287  const Ts &... Vals) {
  1288  std::string Buffer;
> 1289  raw_string_ostream(Buffer) << format(Fmt, Vals...);
  1290  return make_error<StringError>(Buffer, EC);
  1291  }
```

### 4. 298 readers, `src/llvm/include/llvm/Support/HashBuilder.h:208`

```json
{
 "id": "6c7e9f40461094b2",
 "class": "proof",
 "kind": "DerivedIndeterminate",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 298,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/FormatToken.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/HashBuilder.h",
  "line": 208,
  "column": 9
 },
 "symbol": null,
 "message": "DerivedIndeterminate: bindings in alias llvm::HashBuilder<llvm::hashbuilder_detail::HashCodeHasher, llvm::endianness::little>::HasAddHashT<const clang::DirectoryEntry *>",
 "entities": [
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<bool>",
   "kind": null,
   "key": "0cda79421ae3a879540d040584e2b9179aab16a58c8ac79a933856c42c4f9bbd",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::hashbuilder_detail::HashCodeHasher, llvm::endianness::little>::HasAddHashT<const clang::FileEntry *>",
   "kind": null,
   "key": "22debb2718e1921cc3ce2aa2a250db08cfac18c36da0611218313d906570875f",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<clang::ObjCRuntime::Kind>",
   "kind": null,
   "key": "2562911931727c0256233feb88ca06bb84f95f175b06c173ed3e4bc4b6dd9ba3",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<std::__cxx11::basic_string<char>>",
   "kind": null,
   "key": "284cc15d5b1b29e7ebc640a08edc0baf8c3f373758aa389c780e0ba3ec76c103",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<std::pair<std::__cxx11::basic_string<char>, bool>>",
   "kind": null,
   "key": "2ba70947ebb1b75557b75d1c58f7b9e56a05503bb2a6c84f72ee09dc83b92090",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<long>",
   "kind": null,
   "key": "2c1152d0caf171ac074c2f72e85e7ca0ed0c124f2c515498389bd849a482711d",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<clang::DiagnosticOptions::TextDiagnosticFormat>",
   "kind": null,
   "key": "3abe391db3cc1de830f46a12a9e06636a4259217bfc9da7103207f4a29c498f6",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<unsigned long>",
   "kind": null,
   "key": "3bffdaf7286398c86c025608cb3018fbe31dba874cdaca83deeb04d883dd4733",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<clang::frontend::IncludeDirGroup>",
   "kind": null,
   "key": "42f8f879198667f22cf93b1afffba3af3d4744c4443563b8b4fc3e8ded03e8b9",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::MD5, llvm::endianness::little>::HasAddHashT<clang::OverloadsShown>",
   "kind": null,
   "key": "4c0de701a034857a99dd49085be38e7e13b77cb512d6fdd7dac1f08e1d1150b5",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::TruncatedBLAKE3<16>, llvm::endianness::little>::HasAddHashT<unsigned int>",
   "kind": null,
   "key": "5ee333fba6f4ba0a97758700fffb40916329f36757d9e4aa1ddd94dfa6840d71",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "bindings in alias llvm::HashBuilder<llvm::hashbuilder_detail::HashCodeHasher, llvm::endianness::little>::HasAddHashT<const clang::DirectoryEntry *>",
   "kind": null,
   "key": "610e3be209df8926ab17204304c6cfcdb760b7582edfc3d5d64edf5c6df78c3f",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  }
 ],
 "entities_omitted": 36,
 "evidence": "3515ddd7e47cd7fb5c52a8d804e7d8d85f85d00b325bf048c32fb9946ff06ff3",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   206  
   207  template <typename T>
>  208  using HasAddHashT =
   209  decltype(addHash(std::declval<HashBuilder &>(), std::declval<T &>()));
   210  /// Implement hashing for user-defined `struct`s.
```

### 5. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:392`

```json
{
 "id": "d1c77c1a40cfbf92",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 392,
  "column": 19
 },
 "symbol": null,
 "message": "Changed: llvm::DenseMapBase::isPointerIntoBucketsArray(const void *) const",
 "entities": [
  {
   "name": "llvm::DenseMapBase::isPointerIntoBucketsArray(const void *) const",
   "kind": null,
   "key": "b22100d058c910cac24531dbcc66b7a1caf2fd784d19444122047a4a465f23fb",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "60dd8c860e5c69372e6f3b03dd6c10f41bf730036121cd1b8925d501f244fb18",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   390  /// value in the DenseMap).
   391  bool isPointerIntoBucketsArray(const void *Ptr) const {
>  392  return Ptr >= getBuckets() && Ptr < getBucketsEnd();
   393  }
   394  
```

### 6. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:521`

```json
{
 "id": "039fb318e2a14188",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 521,
  "column": 31
 },
 "symbol": null,
 "message": "Changed: llvm::DenseMapBase::makeConstIterator(const type-parameter-0-4 *, const type-parameter-0-4 *, const llvm::DebugEpochBase &, bool) const",
 "entities": [
  {
   "name": "llvm::DenseMapBase::makeConstIterator(const type-parameter-0-4 *, const type-parameter-0-4 *, const llvm::DebugEpochBase &, bool) const",
   "kind": null,
   "key": "b0a3a22309b4900000a49ab35a252449ec471bad5356545e10ae72aa4f51974a",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "5d5d4b4d74259cf940f37d7886d88807b164cbf157586763bb0231850adf0941",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   519  const bool NoAdvance=false) const {
   520  if (shouldReverseIterate<KeyT>()) {
>  521  const BucketT *B = P == getBucketsEnd() ? getBuckets() : P + 1;
   522  return const_iterator(B, E, Epoch, NoAdvance);
   523  }
```

### 7. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:511`

```json
{
 "id": "b203140025b7f8b6",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 511,
  "column": 25
 },
 "symbol": null,
 "message": "Changed: llvm::DenseMapBase::makeIterator(type-parameter-0-4 *, type-parameter-0-4 *, llvm::DebugEpochBase &, bool)",
 "entities": [
  {
   "name": "llvm::DenseMapBase::makeIterator(type-parameter-0-4 *, type-parameter-0-4 *, llvm::DebugEpochBase &, bool)",
   "kind": null,
   "key": "ca20399052ef343ff18b76edd5e761785daf7fb75516ceb69e0a2ce2939b1efc",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "17fa4dcc7c6131685fd386ed09e1bcf91365f2f36d2a432a78c41c853b752cf9",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   509  bool NoAdvance=false) {
   510  if (shouldReverseIterate<KeyT>()) {
>  511  BucketT *B = P == getBucketsEnd() ? getBuckets() : P + 1;
   512  return iterator(B, E, Epoch, NoAdvance);
   513  }
```

### 8. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:1303`

```json
{
 "id": "b69101f036310fd1",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 1303,
  "column": 21
 },
 "symbol": null,
 "message": "Changed: llvm::DenseMapIterator::friend llvm::operator!=(const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &, const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &)",
 "entities": [
  {
   "name": "llvm::DenseMapIterator::friend llvm::operator!=(const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &, const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &)",
   "kind": null,
   "key": "68ed387bf333c72076cea923a826ad7c4427ace00610ee322c402b7b7e03ff24",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "be6aa591c2ca66b5b4ff87617a38ca0e7af8f7262e5d1655e2e4f2cdaa0234db",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
  1301  friend bool operator!=(const DenseMapIterator &LHS,
  1302  const DenseMapIterator &RHS) {
> 1303  return !(LHS == RHS);
  1304  }
  1305  
```

### 9. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:1070`

```json
{
 "id": "8ee8060bd7c3b198",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 1070,
  "column": 33
 },
 "symbol": null,
 "message": "Changed: llvm::SmallDenseMap::copyFrom(const llvm::SmallDenseMap<type-parameter-0-0, type-parameter-0-1, IntBits, type-parameter-0-3, type-parameter-0-4> &)",
 "entities": [
  {
   "name": "llvm::SmallDenseMap::copyFrom(const llvm::SmallDenseMap<type-parameter-0-0, type-parameter-0-1, IntBits, type-parameter-0-3, type-parameter-0-4> &)",
   "kind": null,
   "key": "c863c41177db6956984a7e527a2f7173579f5e450b97bce07dc8798b18c50652",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "39b145989267cfa21ad087f2efcddb581e21b784bf99f6e95d4d83527c8b8870",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
  1068  deallocateBuckets();
  1069  Small = true;
> 1070  if (other.getNumBuckets() > InlineBuckets) {
  1071  Small = false;
  1072  new (getLargeRep()) LargeRep(allocateBuckets(other.getNumBuckets()));
```

### 10. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:1151`

```json
{
 "id": "0c64a8584514c748",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 1151,
  "column": 37
 },
 "symbol": null,
 "message": "Changed: llvm::SmallDenseMap::shrink_and_clear()",
 "entities": [
  {
   "name": "llvm::SmallDenseMap::shrink_and_clear()",
   "kind": null,
   "key": "1496a95f93a7d816c2d8dcb251c953e69079ab8a9954c1c514c305766df88188",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "ae40f5c217ea3396ad0f9b0ef06540ee1dc50095a947efcf144a5996fb51c969",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
  1149  }
  1150  if ((Small && NewNumBuckets <= InlineBuckets) ||
> 1151  (!Small && NewNumBuckets == getLargeRep()->NumBuckets)) {
  1152  this->BaseT::initEmpty();
  1153  return;
```

### 11. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:751`

```json
{
 "id": "1839a69a2a6b07b6",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 751,
  "column": 19
 },
 "symbol": null,
 "message": "Changed: template <class, class, class, class, class> bool llvm::operator!=(const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &, const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &)",
 "entities": [
  {
   "name": "template <class, class, class, class, class> bool llvm::operator!=(const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &, const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &)",
   "kind": null,
   "key": "1af8a2c9049333e328360f17298d7e8e6d8c97a5bdb4d62ce033582f14c567d8",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "3b730d144a631ca29d3157b7aa4a91da4243fea452c4c8e666c7cb740bd73afe",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   749  const DenseMapBase<DerivedT, KeyT, ValueT, KeyInfoT, BucketT> &LHS,
   750  const DenseMapBase<DerivedT, KeyT, ValueT, KeyInfoT, BucketT> &RHS) {
>  751  return !(LHS == RHS);
   752  }
   753  
```

### 12. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:731`

```json
{
 "id": "8d66e5b091eb4494",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 731,
  "column": 21
 },
 "symbol": null,
 "message": "Changed: template <class, class, class, class, class> bool llvm::operator==(const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &, const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &)",
 "entities": [
  {
   "name": "template <class, class, class, class, class> bool llvm::operator==(const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &, const llvm::DenseMapBase<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4> &)",
   "kind": null,
   "key": "6c8e9c99ebaa7a867e6b6ef91f7d7fa4b54d26adb00836ec57d3b796cde5c9f2",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "43c164032f0433a3806687d0a9ad0b01cc966e9487e6522b8fe380f24c3f24ac",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   729  const DenseMapBase<DerivedT, KeyT, ValueT, KeyInfoT, BucketT> &LHS,
   730  const DenseMapBase<DerivedT, KeyT, ValueT, KeyInfoT, BucketT> &RHS) {
>  731  if (LHS.size() != RHS.size())
   732  return false;
   733  
```

### 13. 297 readers, `src/llvm/include/llvm/ADT/DenseMap.h:311`

```json
{
 "id": "71addcb2fa240bd5",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 297,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/MacroCallReconstructor.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/DenseMap.h",
  "line": 311,
  "column": 17
 },
 "symbol": null,
 "message": "Changed: template <class> void llvm::DenseMapBase::insert(type-parameter-1-0, type-parameter-1-0)",
 "entities": [
  {
   "name": "template <class> void llvm::DenseMapBase::insert(type-parameter-1-0, type-parameter-1-0)",
   "kind": null,
   "key": "9cb37102a88c99bb622be528858c0e5d21c81a363c030eec53fd1254fed5f290",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "9d54e23ab34253664bfa1f4e8f2649ac8f94f2a77d638ce133d8a833f3aed76a",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   309  template<typename InputIt>
   310  void insert(InputIt I, InputIt E) {
>  311  for (; I != E; ++I)
   312  insert(*I);
   313  }
```

### 14. 293 readers, `src/llvm/include/llvm/Support/ErrorOr.h:266`

```json
{
 "id": "0a66443fcf9634e2",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 293,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/FormatToken.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/ErrorOr.h",
  "line": 266,
  "column": 28
 },
 "symbol": null,
 "message": "Changed: template <class, class> typename enable_if<std::is_error_code_enum<E>::value || std::is_error_condition_enum<E>::value, bool>::type llvm::operator==(const llvm::ErrorOr<type-parameter-0-0> &, type-parameter-0-1)",
 "entities": [
  {
   "name": "template <class, class> typename enable_if<std::is_error_code_enum<E>::value || std::is_error_condition_enum<E>::value, bool>::type llvm::operator==(const llvm::ErrorOr<type-parameter-0-0> &, type-parameter-0-1)",
   "kind": null,
   "key": "ec9ef49c4df0e2a8df30507f6741a84ecadb8f268029dda2dcfc474ee27c6acd",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "9946ef0e787a65aeaeea96961444838e96947892d118643e11b3b4355ddf3127",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   264  bool>
   265  operator==(const ErrorOr<T> &Err, E Code) {
>  266  return Err.getError() == Code;
   267  }
   268  
```

### 15. 291 readers, `src/llvm/include/llvm/ADT/StringSet.h:55`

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
  "count": 291,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/BreakableToken.cpp"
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
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "ca7b719f74fee9747f4d4c5779e09cdfff4cd8f421bf6f449f29fe8b47bd2bdc",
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

### 16. 291 readers, `src/llvm/include/llvm/ADT/StringSet.h:33`

```json
{
 "id": "3d8e1714a3c8cfdd",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 291,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/BreakableToken.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringSet.h",
  "line": 33,
  "column": 17
 },
 "symbol": null,
 "message": "Changed: template <class> llvm::StringSet::StringSet<AllocatorTy>(type-parameter-1-0 &&)",
 "entities": [
  {
   "name": "template <class> llvm::StringSet::StringSet<AllocatorTy>(type-parameter-1-0 &&)",
   "kind": null,
   "key": "daac5bf77ffd91aa15e89a722858236fc626705dea7f4d7fd60fadd8cf179400",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "8749ba5c5a044db922e22d16795df6b00e1f81fddf324816fa65b73ac3ad7e65",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
    31  }
    32  template <typename Container> explicit StringSet(Container &&C) {
>   33  for (auto &&Str : C)
    34  insert(Str);
    35  }
```

### 17. 291 readers, `src/llvm/include/llvm/ADT/StringSet.h:44`

```json
{
 "id": "8d5b3977ed80f9cf",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 291,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/BreakableToken.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/StringSet.h",
  "line": 44,
  "column": 33
 },
 "symbol": null,
 "message": "Changed: template <class> void llvm::StringSet::insert(type-parameter-1-0, type-parameter-1-0)",
 "entities": [
  {
   "name": "template <class> void llvm::StringSet::insert(type-parameter-1-0, type-parameter-1-0)",
   "kind": null,
   "key": "d361afcefa2a71fc1f3ca03cf0e42fcc48bf4f21574709cb9b789836b9386291",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "27d97ad6aff265e445d70c971b9806ce72223efa8543ce0151c804d5126ecf40",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
    42  template <typename InputIt>
    43  void insert(InputIt begin, InputIt end) {
>   44  for (auto it = begin; it != end; ++it)
    45  insert(*it);
    46  }
```

### 18. 290 readers, `src/llvm/include/llvm/ADT/MapVector.h:163`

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
  "count": 290,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/UnwrappedLineParser.cpp"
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
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "a335336075483a00a3b9f234700d9dfd1614ecde20c875b0f9e53acdd4b6fb1b",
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

### 19. 290 readers, `src/llvm/include/llvm/ADT/MapVector.h:214`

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
  "count": 290,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/UnwrappedLineParser.cpp"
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
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "e79f4d4e3b297798b35981ba22bc46b1ec0613a10ec5287c8490d698e04c40ab",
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

### 20. 290 readers, `src/llvm/include/llvm/ADT/MapVector.h:196`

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
  "count": 290,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/UnwrappedLineParser.cpp"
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
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "41d3f949c6c1dc1496a12ec57dce46442cabb89b9219402bfff68146b840e2cb",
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

### 21. 290 readers, `src/llvm/include/llvm/ADT/MapVector.h:169`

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
  "count": 290,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/UnwrappedLineParser.cpp"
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
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "dcee722ccc5cb56b42bec9c29c706d8013480c53c0113b0f20aee8e7d24a9559",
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

### 22. 290 readers, `src/llvm/include/llvm/ADT/MapVector.h:175`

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
  "count": 290,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/UnwrappedLineParser.cpp"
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
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "d2286a1c75cef1ebf6093d0d8938743a5d1b2cd4f9211d67a40983bb98869690",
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

### 23. 290 readers, `src/llvm/include/llvm/ADT/MapVector.h:114`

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
  "count": 290,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/UnwrappedLineParser.cpp"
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
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "7731f1adef295f7c48aaa3a37949b8ef24760ca541b5ae8ceea6041bc7d4bfe1",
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

### 24. 290 readers, `src/llvm/include/llvm/ADT/MapVector.h:231`

```json
{
 "id": "873aed58420e0d60",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 290,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/UnwrappedLineParser.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/ADT/MapVector.h",
  "line": 231,
  "column": 43
 },
 "symbol": null,
 "message": "Changed: template <class> void llvm::MapVector::remove_if(type-parameter-1-0)",
 "entities": [
  {
   "name": "template <class> void llvm::MapVector::remove_if(type-parameter-1-0)",
   "kind": null,
   "key": "55b760639ec66444fb78a2fc736e067813b1f11c78c0786dd8bbb66e7304bf61",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 10,
 "evidence": "23c6a71bd2d2f97302f0ea87b7c991705cae6e93a1c7e3ec5b0cd09ab64d4957",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   229  void MapVector<KeyT, ValueT, MapType, VectorType>::remove_if(Function Pred) {
   230  auto O = Vector.begin();
>  231  for (auto I = O, E = Vector.end(); I != E; ++I) {
   232  if (Pred(*I)) {
   233  // Erase from the map.
```

### 25. 287 readers, `src/llvm/include/llvm/Support/FormatProviders.h:410`

```json
{
 "id": "1c0d57e0fd240bbf",
 "class": "proof",
 "kind": "Changed",
 "label": "gap",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 287,
  "first": [
   "src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp",
   "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp",
   "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp",
   "src/clang/examples/PluginsOrder/PluginsOrder.cpp",
   "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp"
  ],
  "witness": "src/clang/lib/Format/WhitespaceManager.cpp"
 },
 "place": {
  "file": "src/llvm/include/llvm/Support/FormatProviders.h",
  "line": 410,
  "column": 18
 },
 "symbol": null,
 "message": "Changed: llvm::format_provider<llvm::iterator_range<type-parameter-0-0>, void>::format(const llvm::iterator_range<type-parameter-0-0> &, llvm::raw_ostream &, llvm::StringRef)",
 "entities": [
  {
   "name": "llvm::format_provider<llvm::iterator_range<type-parameter-0-0>, void>::format(const llvm::iterator_range<type-parameter-0-0> &, llvm::raw_ostream &, llvm::StringRef)",
   "kind": null,
   "key": "3d06ec14a23fe4ec9171f19459a13b0955ee1f85a663c4958902672982d3e392",
   "role": "enclosing",
   "side": "read_only",
   "owned": null
  },
  {
   "name": "clang::ASTNodeTraverser",
   "kind": "class_template",
   "key": "0862adef7cd7e203de94bb40bbd827f4d540299b202cae96e362b417c3f377c7",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::gtest_allow_ignore_ImportOpenCLPipe",
   "kind": "variable",
   "key": "0cd96616e10dbb15d1e0d7287c242cee2d632a6173b5ff205221af8d7dd150c5",
   "role": "near",
   "side": "moves",
   "owned": true,
   "local_to": "src/clang/unittests/AST/ASTImporterTest.cpp"
  },
  {
   "name": "clang::dataflow::MapLattice",
   "kind": "class_template",
   "key": "40edd737b81994ef4663962522e2a159fa980ce531c6e24798e42740fbf0316c",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::detail::isSameMethod",
   "kind": "function_template",
   "key": "4115726605a321eafdfa4a58ef62e309786472fde219881c382d60e8b59b96be",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::ast_matchers::ExtendWithOptions",
   "kind": "function_template",
   "key": "427b6132079f891d936cc44fa53910de7d7c2ad75c6e1a68f571bdd738a2b833",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::ASTMatchSwitchBuilder",
   "kind": "class_template",
   "key": "4b2114440fed93ac5884406ad05064ccf5332d147215ae2f83914d814bb767a5",
   "role": "near",
   "side": "moves",
   "owned": true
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
   "name": "clang::transformer::applyFirst",
   "kind": "function_template",
   "key": "5b7c869f90ba941851bf46d0fee4509f9062c96606c4787ab5e0f894ff0f8c28",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "649680fd96ff04d5c3fed1a64bf4b15fe37e41e6156a3c5be50f78a972ad47f5",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::dataflow::operator<<",
   "kind": "function_template",
   "key": "6b375d9ef4e8d5d1bd29e9078ea884f2f7c9d91651400848f06824e416381bfd",
   "role": "near",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::finalize",
   "kind": "function_template",
   "key": "6b4c65ae2cc99ed923d250879934c6fc8f9382feafc8f27e6c1f914ce5507266",
   "role": "near",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 9,
 "evidence": "a2d064395301c158f7a4eb1e6afe4a559cac3a601c611a1939a37f01e14bed3b",
 "tried": [],
 "resolutions": [],
 "step": "none, a gap of the tool (proof)"
}
```

```cpp
   408  auto Begin = V.begin();
   409  auto End = V.end();
>  410  if (Begin != End) {
   411  auto Adapter = support::detail::build_format_adapter(*Begin);
   412  Adapter.format(Stream, ArgStyle);
```

## 7. The 15 most frequent first errors

different texts 0

| Images | First error | Its most frequent place | Images there | The line in the source | The line in the image | One reader |
|---|---|---|---|---|---|---|

first errors by file of their place: 

## 8. `clang::subsumes`, SemaConcept.h:277

items at SemaConcept.h or that name `subsumes`: 0

refutations that name it: 0, by reason {}
