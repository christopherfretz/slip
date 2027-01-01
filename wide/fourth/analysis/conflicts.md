# The two conflicts in full

```json
{
 "id": "63ef0c6c1e6f3516",
 "class": "collision/declaration",
 "kind": "digest_unknown",
 "label": "conflict",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 1,
  "first": [
   "src/clang/lib/AST/CommentParser.cpp"
  ],
  "witness": "src/clang/lib/AST/CommentParser.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/AST/CommentSema.h",
  "line": 26,
  "column": 7
 },
 "declaration": {
  "file": "src/llvm/include/llvm/Support/SourceMgr.h",
  "line": 31,
  "column": 7
 },
 "symbol": null,
 "message": "the outcome digest is unknown: source: the front end refuses the move of the plan: DestinationCollision OneEntity(ClassOrEnum): `clang::SourceMgr` and `llvm::SourceMgr`, at src/clang/include/clang/AST/CommentSema.h:26 and src/llvm/include/llvm/Support/SourceMgr.h:31",
 "digest_reason": "source: the front end refuses the move of the plan: DestinationCollision OneEntity(ClassOrEnum): `clang::SourceMgr` and `llvm::SourceMgr`",
 "live_rows_not_equal": {
  "least": 2,
  "most": 2
 },
 "records": {
  "count": 73,
  "first": [
   {
    "kind": "Changed",
    "entity": "llvm::DenseMap::operator=(const llvm::DenseMap<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3> &)",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 811,
     "column": 10
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapBase::erase(llvm::DenseMapIterator<type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, type-parameter-0-4, false>)",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 357,
     "column": 28
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapBase::initEmpty()",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 424,
     "column": 15
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapBase::isPointerIntoBucketsArray(const void *) const",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 392,
     "column": 19
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapBase::makeConstIterator(const type-parameter-0-4 *, const type-parameter-0-4 *, const llvm::DebugEpochBase &, bool) const",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 521,
     "column": 31
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapBase::makeIterator(type-parameter-0-4 *, type-parameter-0-4 *, llvm::DebugEpochBase &, bool)",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 511,
     "column": 25
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapBase::moveFromOldBuckets(type-parameter-0-4 *, type-parameter-0-4 *)",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 453,
     "column": 17
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapIterator::friend llvm::operator!=(const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &, const llvm::DenseMapIterator<type-parameter-0-0, type-parameter-0-1, type-parameter-0-2, type-parameter-0-3, _Move> &)",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 1303,
     "column": 21
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::DenseMapIterator::operator->() const",
    "place": {
     "file": "src/llvm/include/llvm/ADT/DenseMap.h",
     "line": 1288,
     "column": 21
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::ErrorHandlerTraits",
    "place": {
     "file": "src/llvm/include/llvm/Support/Error.h",
     "line": 835,
     "column": 7
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::ErrorInfo::classID()",
    "place": {
     "file": "src/llvm/include/llvm/Support/Error.h",
     "line": 359,
     "column": 52
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::ErrorInfo::dynamicClassID() const",
    "place": {
     "file": "src/llvm/include/llvm/Support/Error.h",
     "line": 361,
     "column": 67
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::ErrorOr::getStorage()",
    "place": {
     "file": "src/llvm/include/llvm/Support/ErrorOr.h",
     "line": 237,
     "column": 46
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::ErrorOr::getStorage() const",
    "place": {
     "file": "src/llvm/include/llvm/Support/ErrorOr.h",
     "line": 242,
     "column": 52
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::ErrorOr::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const",
    "place": {
     "file": "src/llvm/include/llvm/Support/ErrorOr.h",
     "line": 233,
     "column": 60
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::ErrorOr::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *)",
    "place": {
     "file": "src/llvm/include/llvm/Support/ErrorOr.h",
     "line": 230,
     "column": 13
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::Expected::getStorage()",
    "place": {
     "file": "src/llvm/include/llvm/Support/Error.h",
     "line": 683,
     "column": 46
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::Expected::getStorage() const",
    "place": {
     "file": "src/llvm/include/llvm/Support/Error.h",
     "line": 688,
     "column": 52
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::Expected::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const",
    "place": {
     "file": "src/llvm/include/llvm/Support/Error.h",
     "line": 679,
     "column": 60
    }
   },
   {
    "kind": "Changed",
    "entity": "llvm::Expected::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *)",
    "place": {
     "file": "src/llvm/include/llvm/Support/Error.h",
     "line": 677,
     "column": 42
    }
   }
  ]
 },
 "entities": [
  {
   "name": "clang::SourceMgr",
   "kind": "class",
   "key": "5568b6c1e0e474a57ca41b24f26570534da72a0fff2f90cee5d0860b3fcb8aed",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "llvm::SourceMgr",
   "kind": null,
   "key": null,
   "role": "other",
   "side": "read_only",
   "owned": null
  }
 ],
 "entities_omitted": 0,
 "evidence": {
  "id": "d09e4d59e1d6dcf5699d016d7064b12eed881bc0973dcbb488fb5b5a5662c1af",
  "digest": [
   {
    "row": "class",
    "verdict": "unknown",
    "components": [],
    "reason": "source: the front end refuses the move of the plan: DestinationCollision OneEntity(ClassOrEnum): `clang::SourceMgr` and `llvm::SourceMgr`, at src/clang/include/clang/AST/CommentSema.h:26 and src/llvm/include/llvm/Support/SourceMgr.h:31",
    "name": "clang::SourceMgr",
    "file": "src/clang/include/clang/AST/CommentSema.h",
    "offset": 879,
    "key": null
   },
   {
    "row": "class",
    "verdict": "unknown",
    "components": [],
    "reason": "source: the front end refuses the move of the plan: DestinationCollision OneEntity(ClassOrEnum): `clang::SourceMgr` and `llvm::SourceMgr`, at src/clang/include/clang/AST/CommentSema.h:26 and src/llvm/include/llvm/Support/SourceMgr.h:31",
    "name": "llvm::SourceMgr",
    "file": "src/llvm/include/llvm/Support/SourceMgr.h",
    "offset": 1016,
    "key": null
   }
  ]
 },
 "tried": [],
 "resolutions": [
  {
   "step": "rename",
   "line": "rename clang::SourceMgr SourceMgr_clang class",
   "command": "slip rename --from clang::SourceMgr --to SourceMgr_clang --kind class --free-in llvm --db OUT/section.json --owned src/clang/lib/AST --owned src/clang/include/clang/AST --owned src/clang/unittests/AST --owned src/clang/lib/Basic --owned src/clang/include/clang/Basic --owned src/clang/unittests/Basic --owned src/clang/lib/Sema --owned src/clang/include/clang/Sema --owned src/clang/unittests/Sema --owned src/clang/lib/Support --owned src/clang/include/clang/Support --owned src/clang/unittests/Support --owned src/clang/include/clang/Config --owned src/clang/include/clang/CIR --owned src/clang/tools/clang-check --owned src/clang/tools/clang-diff --owned src/clang/tools/clang-import-test --owned build/tools/clang/lib/AST --owned build/tools/clang/include/clang/AST --owned build/tools/clang/unittests/AST --owned build/tools/clang/lib/Basic --owned build/tools/clang/include/clang/Basic --owned build/tools/clang/unittests/Basic --owned build/tools/clang/lib/Sema --owned build/tools/clang/include/clang/Sema --owned build/tools/clang/unittests/Sema --owned build/tools/clang/lib/Support --owned build/tools/clang/unittests/Support --owned build/tools/clang/include/clang/Config --owned build/tools/clang/tools/clang-check --owned build/tools/clang/tools/clang-diff --owned build/tools/clang/tools/clang-import-test --owned src/clang/lib/Analysis --owned src/clang/include/clang/Analysis --owned src/clang/unittests/Analysis --owned src/clang/lib/CrossTU --owned src/clang/include/clang/CrossTU --owned src/clang/unittests/CrossTU --owned src/clang/lib/Index --owned src/clang/include/clang/Index --owned src/clang/unittests/Index --owned src/clang/lib/IndexSerialization --owned src/clang/include/clang/IndexSerialization --owned src/clang/lib/StaticAnalyzer --owned src/clang/include/clang/StaticAnalyzer --owned src/clang/unittests/StaticAnalyzer --owned src/clang/tools/clang-extdef-mapping --owned build/tools/clang/lib/Analysis --owned build/tools/clang/unittests/Analysis --owned build/tools/clang/lib/CrossTU --owned build/tools/clang/unittests/CrossTU --owned build/tools/clang/lib/Index --owned build/tools/clang/unittests/Index --owned build/tools/clang/lib/IndexSerialization --owned build/tools/clang/lib/StaticAnalyzer --owned build/tools/clang/include/clang/StaticAnalyzer --owned build/tools/clang/unittests/StaticAnalyzer --owned build/tools/clang/tools/clang-extdef-mapping --owned src/clang/lib/CodeGen --owned src/clang/include/clang/CodeGen --owned src/clang/unittests/CodeGen --owned src/clang/lib/DirectoryWatcher --owned src/clang/include/clang/DirectoryWatcher --owned src/clang/unittests/DirectoryWatcher --owned src/clang/lib/Driver --owned src/clang/include/clang/Driver --owned src/clang/unittests/Driver --owned src/clang/lib/ExtractAPI --owned src/clang/include/clang/ExtractAPI --owned src/clang/lib/Frontend --owned src/clang/include/clang/Frontend --owned src/clang/unittests/Frontend --owned src/clang/lib/FrontendTool --owned src/clang/include/clang/FrontendTool --owned src/clang/lib/InstallAPI --owned src/clang/include/clang/InstallAPI --owned src/clang/unittests/InstallAPI --owned src/clang/lib/Interpreter --owned src/clang/include/clang/Interpreter --owned src/clang/unittests/Interpreter --owned src/clang/lib/Parse --owned src/clang/include/clang/Parse --owned src/clang/lib/Serialization --owned src/clang/include/clang/Serialization --owned src/clang/unittests/Serialization --owned src/clang/tools/amdgpu-arch --owned src/clang/tools/clang-installapi --owned src/clang/tools/clang-linker-wrapper --owned src/clang/tools/clang-nvlink-wrapper --owned src/clang/tools/clang-offload-bundler --owned src/clang/tools/clang-offload-packager --owned src/clang/tools/clang-repl --owned src/clang/tools/clang-shlib --owned src/clang/tools/driver --owned src/clang/tools/nvptx-arch --owned build/tools/clang/lib/CodeGen --owned build/tools/clang/unittests/CodeGen --owned build/tools/clang/lib/DirectoryWatcher --owned build/tools/clang/unittests/DirectoryWatcher --owned build/tools/clang/lib/Driver --owned build/tools/clang/include/clang/Driver --owned build/tools/clang/unittests/Driver --owned build/tools/clang/lib/ExtractAPI --owned build/tools/clang/lib/Frontend --owned build/tools/clang/unittests/Frontend --owned build/tools/clang/lib/FrontendTool --owned build/tools/clang/lib/InstallAPI --owned build/tools/clang/unittests/InstallAPI --owned build/tools/clang/lib/Interpreter --owned build/tools/clang/unittests/Interpreter --owned build/tools/clang/lib/Parse --owned build/tools/clang/include/clang/Parse --owned build/tools/clang/lib/Serialization --owned build/tools/clang/include/clang/Serialization --owned build/tools/clang/unittests/Serialization --owned build/tools/clang/tools/amdgpu-arch --owned build/tools/clang/tools/clang-installapi --owned build/tools/clang/tools/clang-linker-wrapper --owned build/tools/clang/tools/clang-nvlink-wrapper --owned build/tools/clang/tools/clang-offload-bundler --owned build/tools/clang/tools/clang-offload-packager --owned build/tools/clang/tools/clang-repl --owned build/tools/clang/tools/clang-shlib --owned build/tools/clang/tools/driver --owned build/tools/clang/tools/nvptx-arch --owned src/clang/lib/APINotes --owned src/clang/include/clang/APINotes --owned src/clang/lib/ARCMigrate --owned src/clang/include/clang/ARCMigrate --owned src/clang/lib/ASTMatchers --owned src/clang/include/clang/ASTMatchers --owned src/clang/unittests/ASTMatchers --owned src/clang/lib/Edit --owned src/clang/include/clang/Edit --owned src/clang/lib/Format --owned src/clang/include/clang/Format --owned src/clang/unittests/Format --owned src/clang/lib/Lex --owned src/clang/include/clang/Lex --owned src/clang/unittests/Lex --owned src/clang/lib/Rewrite --owned src/clang/include/clang/Rewrite --owned src/clang/unittests/Rewrite --owned src/clang/lib/Testing --owned src/clang/include/clang/Testing --owned src/clang/lib/Tooling --owned src/clang/include/clang/Tooling --owned src/clang/unittests/Tooling --owned src/clang/unittests/Rename --owned src/clang/unittests/libclang --owned src/clang/tools/apinotes-test --owned src/clang/tools/arcmt-test --owned src/clang/tools/c-index-test --owned src/clang/tools/clang-format --owned src/clang/tools/clang-fuzzer --owned src/clang/tools/clang-refactor --owned src/clang/tools/clang-rename --owned src/clang/tools/clang-scan-deps --owned src/clang/tools/diagtool --owned src/clang/tools/libclang --owned src/clang/examples --owned build/tools/clang/lib/APINotes --owned build/tools/clang/lib/ARCMigrate --owned build/tools/clang/lib/ASTMatchers --owned build/tools/clang/unittests/ASTMatchers --owned build/tools/clang/lib/Edit --owned build/tools/clang/lib/Format --owned build/tools/clang/unittests/Format --owned build/tools/clang/lib/Lex --owned build/tools/clang/unittests/Lex --owned build/tools/clang/lib/Rewrite --owned build/tools/clang/unittests/Rewrite --owned build/tools/clang/lib/Testing --owned build/tools/clang/lib/Tooling --owned build/tools/clang/include/clang/Tooling --owned build/tools/clang/unittests/Tooling --owned build/tools/clang/unittests/Rename --owned build/tools/clang/unittests/libclang --owned build/tools/clang/tools/apinotes-test --owned build/tools/clang/tools/arcmt-test --owned build/tools/clang/tools/c-index-test --owned build/tools/clang/tools/clang-format --owned build/tools/clang/tools/clang-fuzzer --owned build/tools/clang/tools/clang-refactor --owned build/tools/clang/tools/clang-rename --owned build/tools/clang/tools/clang-scan-deps --owned build/tools/clang/tools/diagtool --owned build/tools/clang/tools/libclang --owned build/tools/clang/examples --store OUT/store --memory 77309411328 --write",
   "effect": "each class `clang::SourceMgr` is named `SourceMgr_clang`, and the two names do not meet"
  },
  {
   "step": "stay",
   "line": "stay clang::SourceMgr",
   "command": null,
   "effect": "clang::SourceMgr does not move"
  }
 ]
}
```

```json
{
 "id": "9e8bc6697f009bb3",
 "class": "collision/declaration",
 "kind": "ownership_merge",
 "label": "conflict",
 "state": "open",
 "order": 1,
 "blocks": "refused",
 "readers": {
  "count": 0,
  "first": [],
  "witness": null
 },
 "place": {
  "file": "src/clang/include/clang/Analysis/Analyses/Dominators.h",
  "line": 38,
  "column": 1
 },
 "symbol": null,
 "message": "ownership_merge",
 "entities": [
  {
   "name": "clang::DomTreeNode",
   "kind": "alias",
   "key": "11bb2b9f6379b83850303b0f42305446aefa4a7af003f2348f5770aa14db254e",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "llvm::DomTreeNode",
   "kind": "alias",
   "key": "b8b8e06bdc901b9be8b576534cbc6eb6fa7a75020a3b009dfd56e0bd736484e2",
   "role": "other",
   "side": "read_only",
   "owned": null
  }
 ],
 "entities_omitted": 0,
 "evidence": "d09e4d59e1d6dcf5699d016d7064b12eed881bc0973dcbb488fb5b5a5662c1af",
 "tried": [],
 "resolutions": [
  {
   "step": "stay",
   "line": "stay clang::DomTreeNode",
   "command": null,
   "effect": "clang::DomTreeNode does not move"
  }
 ]
}
```
