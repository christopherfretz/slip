## The list

items 7678, roots 1357, conflicts 2, gaps 7676, classes `{"spelling": 7264, "collision/declaration": 2, "collision/binding": 0, "proof": 412, "unattributed": 0}`

readers `{"total": 1242, "accepted": 165, "not_parsed": 1054, "refused": 23, "no_verdict": 0}`; tool gaps 0

| Items | Roots | Most readers of one item | Label / class / kind |
|---|---|---|---|
| 2214 | 2 | 319 | gap / spelling / sema_undeclared_var_use |
| 1368 | 376 | 270 | gap / spelling / parse_expected_namespace_name |
| 1113 | 0 | 1 | gap / spelling / sema_member_def_no_match |
| 886 | 0 | 7 | gap / spelling / sema_unknown_typename |
| 557 | 557 | 6 | gap / spelling / place_read_two_ways |
| 472 | 0 | 3 | gap / spelling / sema_ovl_no_viable_member_function_in_call |
| 414 | 0 | 1 | gap / spelling / parse_expected_unqualified_id |
| 397 | 397 | 22 | gap / proof / Changed |
| 86 | 0 | 1 | gap / spelling / parse_expected_expression |
| 28 | 2 | 160 | gap / spelling / sema_no_member |
| 18 | 1 | 78 | gap / spelling / sema_invalid_operands |
| 16 | 1 | 117 | gap / spelling / sema_ovl_no_viable_function_in_call |
| 11 | 1 | 1 | gap / spelling / sema_ambiguous_reference |
| 10 | 0 | 10 | gap / spelling / sema_no_viable_conversion |
| 9 | 1 | 167 | gap / spelling / sema_member_decl_no_match |
| 8 | 0 | 117 | gap / spelling / sema_virt_spec_not_virtual |
| 6 | 0 | 1 | gap / spelling / sema_member_call_without_object |
| 6 | 0 | 1 | gap / spelling / sema_redefinition_different_type |
| 5 | 1 | 319 | gap / spelling / parse_expected |
| 5 | 5 | 11 | gap / proof / Removed |
| 5 | 5 | 11 | gap / proof / Added |
| 4 | 0 | 117 | gap / spelling / sema_ovl_no_conversion_in_cast |
| 3 | 3 | 22 | gap / proof / DerivedChanged |
| 3 | 0 | 1 | gap / spelling / sema_ovl_no_viable_ctor |
| 3 | 0 | 1 | gap / spelling / sema_redefinition_different_kind |
| 3 | 0 | 1 | gap / spelling / sema_expected_class_or_namespace |
| 3 | 0 | 1 | gap / spelling / parse_expected_semi_toplevel |
| 3 | 0 | 1 | gap / spelling / sema_ref_non_value |
| 3 | 0 | 1 | gap / spelling / sema_unexpected_typedef_ident |
| 3 | 0 | 1 | gap / spelling / sema_auto_var_in_own_initializer |
| 2 | 2 | 1 | gap / proof / DerivedIndeterminate |
| 2 | 0 | 2 | gap / spelling / sema_ovl_no_viable_object_call |
| 2 | 0 | 1 | gap / spelling / sema_init_not_base |
| 2 | 0 | 1 | gap / spelling / parse_expected_class_name |
| 2 | 0 | 1 | gap / spelling / parse_expected_lparen_after_type |
| 1 | 1 | 1 | conflict / collision/declaration / digest_unknown |
| 1 | 1 | 0 | gap / spelling / opening_not_written |
| 1 | 1 | 0 | conflict / collision/declaration / ownership_merge |
| 1 | 0 | 1 | gap / spelling / sema_assign_incompatible_pointer |
| 1 | 0 | 1 | gap / spelling / sema_assign_incompatible |
| 1 | 0 | 1 | gap / spelling / sema_template_implicit_instantiate_undefined |

## The places of the old run

- `ASTMatchers/Dynamic/Registry.cpp:75`: 0 items at the line, 0 in the file; opening not written: no
- `AST/ASTFwd.h:17`: 0 items at the line, 0 in the file; opening not written: no
- `AST/Attr.h:35`: 0 items at the line, 0 in the file; opening not written: no

`place_read_two_ways`: 557 items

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
```json
{
 "id": "97360cd8f303ca89",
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
  "line": 24,
  "column": 11
 },
 "read_by": 511,
 "texts": [
  {
   "entity": "clang::WhileStmt",
   "text": "WhileStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::WhileStmt",
   "text": "WhileStmt",
   "edit": false,
   "readers": 510
  },
  {
   "entity": "clang::WhileStmt",
   "text": "::llvm::WhileStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::WhileStmt",
   "text": "::llvm::WhileStmt",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::WhileStmt",
   "text": "::llvm::WhileStmt",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::WhileStmt needs `::llvm::WhileStmt`; clang::WhileStmt needs `WhileStmt`; clang::WhileStmt stays `WhileStmt`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::WhileStmt",
   "kind": "class",
   "key": "3fe5f3b92cdf2af5264e0775ddf3807528a2319764b22155c312d362348e0367",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "4771406ee9b24aec81ef8e0cb27cc89a0ea8fd9f269906debdb029d4b917a1e6",
 "tried": [
  {
   "spelling": "WhileStmt",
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
   "line": "stay clang::WhileStmt",
   "command": null,
   "effect": "clang::WhileStmt does not move",
   "workaround": true
  }
 ]
}
```
```json
{
 "id": "df4e07b57a744128",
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
  "line": 34,
  "column": 11
 },
 "read_by": 532,
 "texts": [
  {
   "entity": "clang::LabelStmt",
   "text": "LabelStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::LabelStmt",
   "text": "LabelStmt",
   "edit": false,
   "readers": 531
  },
  {
   "entity": "clang::LabelStmt",
   "text": "::llvm::LabelStmt",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::LabelStmt",
   "text": "::llvm::LabelStmt",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::LabelStmt",
   "text": "::llvm::LabelStmt",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::LabelStmt needs `::llvm::LabelStmt`; clang::LabelStmt needs `LabelStmt`; clang::LabelStmt stays `LabelStmt`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::LabelStmt",
   "kind": "class",
   "key": "147aed2b4497e5404f3c31e48083a2270d8045dc6ae052a2886a25ba866e377f",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "99998b2225373cde652eccd4ee5b7a3606fe4f6177f89a702273faff177211af",
 "tried": [
  {
   "spelling": "LabelStmt",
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
   "line": "stay clang::LabelStmt",
   "command": null,
   "effect": "clang::LabelStmt does not move",
   "workaround": true
  }
 ]
}
```
```json
{
 "id": "2fcfdc723133c7bb",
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
  "line": 44,
  "column": 11
 },
 "read_by": 444,
 "texts": [
  {
   "entity": "clang::VAArgExpr",
   "text": "VAArgExpr",
   "edit": false,
   "readers": 444
  },
  {
   "entity": "clang::VAArgExpr",
   "text": "::llvm::VAArgExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::VAArgExpr needs `::llvm::VAArgExpr`; clang::VAArgExpr stays `VAArgExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::VAArgExpr",
   "kind": "class",
   "key": "ea737ecf3457333422767a08d8fce1fb47217338b598398da68342cdbf159f2a",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "8c3d7bfdeddf262dca389e579dc23ff957a7f9960cc39d0925e8b4ca3a3f0b3d",
 "tried": [
  {
   "spelling": "VAArgExpr",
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
   "line": "stay clang::VAArgExpr",
   "command": null,
   "effect": "clang::VAArgExpr does not move",
   "workaround": true
  }
 ]
}
```
```json
{
 "id": "b2584e21a7d07160",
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
  "line": 56,
  "column": 26
 },
 "read_by": 512,
 "texts": [
  {
   "entity": "clang::UnaryExprOrTypeTraitExpr",
   "text": "UnaryExprOrTypeTraitExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::UnaryExprOrTypeTraitExpr",
   "text": "UnaryExprOrTypeTraitExpr",
   "edit": false,
   "readers": 511
  },
  {
   "entity": "clang::UnaryExprOrTypeTraitExpr",
   "text": "::llvm::UnaryExprOrTypeTraitExpr",
   "edit": false,
   "readers": 1
  },
  {
   "entity": "clang::UnaryExprOrTypeTraitExpr",
   "text": "::llvm::UnaryExprOrTypeTraitExpr",
   "edit": true,
   "readers": 1
  },
  {
   "entity": "clang::UnaryExprOrTypeTraitExpr",
   "text": "::llvm::UnaryExprOrTypeTraitExpr",
   "edit": true,
   "readers": 3
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::UnaryExprOrTypeTraitExpr needs `::llvm::UnaryExprOrTypeTraitExpr`; clang::UnaryExprOrTypeTraitExpr needs `UnaryExprOrTypeTraitExpr`; clang::UnaryExprOrTypeTraitExpr stays `UnaryExprOrTypeTraitExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::UnaryExprOrTypeTraitExpr",
   "kind": "class",
   "key": "14ebc0818f787d23acf609e9e9340b99b7654125d84e43227bf2d71f0f01da62",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "eb459b924c45996c78fe493ef8e9c33502da86ca561d1804dd0bada5e2d8ff01",
 "tried": [
  {
   "spelling": "UnaryExprOrTypeTraitExpr",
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
   "line": "stay clang::UnaryExprOrTypeTraitExpr",
   "command": null,
   "effect": "clang::UnaryExprOrTypeTraitExpr does not move",
   "workaround": true
  }
 ]
}
```
```json
{
 "id": "1359c7b2f9120b5b",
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
  "line": 62,
  "column": 10
 },
 "read_by": 443,
 "texts": [
  {
   "entity": "clang::TypoExpr",
   "text": "TypoExpr",
   "edit": false,
   "readers": 443
  },
  {
   "entity": "clang::TypoExpr",
   "text": "::llvm::TypoExpr",
   "edit": true,
   "readers": 4
  }
 ],
 "symbol": null,
 "message": "one place of a macro is read as entities that need different text, so it keeps its own: clang::TypoExpr needs `::llvm::TypoExpr`; clang::TypoExpr stays `TypoExpr`, since a reader declares or pastes the name, or finds a local one",
 "entities": [
  {
   "name": "clang::TypoExpr",
   "kind": "class",
   "key": "ba4782e8c3212a917eedb8e04bd45939b99d5e0997511e23cc0115f0835c0b43",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "acb707a64cf4739ca12fd60d800a988035e8e8802ce33fedd2ad5cda12172620",
 "tried": [
  {
   "spelling": "TypoExpr",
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
   "line": "stay clang::TypoExpr",
   "command": null,
   "effect": "clang::TypoExpr does not move",
   "workaround": true
  }
 ]
}
```

Openings not written at the end: 1

- `src/clang/unittests/Analysis/FlowSensitive/SolverTest.h:17` stay_not_honoured, 1: `clang::dataflow::test::SolverTest`

## Pins by the plan they came before

| Before plan | New pins | Why |
|---|---|---|
| 2 | 1 | {'unwritten_opening:stay_not_honoured': 1} |

| Map round | Opening | Said | New pins |
|---|---|---|---|
| 1 | `src/clang/unittests/Analysis/FlowSensitive/SolverTest.h:17` | stay_not_honoured | 1 |

## Readers not accepted

| Readers | The pass says |
|---|---|
| 1047 | not_parsed ownership spelling site_blinded |
| 122 | mismatch ownership spelling site_blinded |
| 41 | mismatch ownership site_blinded |
| 11 | ownership |
| 9 | ownership site_blinded |
| 7 | not_parsed ownership site_blinded |
| 5 | mismatch ownership |

| Distinct readers | Refuted by |
|---|---|
| 1054 | diagnostic |
| 80 | finding: Changed |
| 72 | finding: Removed |
| 71 | finding: Added |
| 44 | finding: DerivedIndeterminate |
| 24 | finding: DerivedChanged |
| 1 | ownership_merge: merge |

## Images that do not parse

readers with an error 1054, with a first error named 1054

| Readers | First error | Place (line counted at the image's offset in the source: near, not exact) | One reader |
|---|---|---|---|
| 134 | expected identifier | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:75` | `src/clang/lib/StaticAnalyzer/Checkers/ReturnPointerRangeChecker.cpp` |
| 132 | expected namespace name | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` | `src/clang/unittests/Tooling/Syntax/BuildTreeTest.cpp` |
| 118 | no member named 'clang' in the global namespace | `src/clang/include/clang/AST/RecursiveASTVisitor.h:631` | `src/clang/lib/ARCMigrate/TransRetainReleaseDealloc.cpp` |
| 104 | no member named 'clang' in the global namespace | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:233` | `src/clang/unittests/Analysis/FlowSensitive/TestingSupportTest.cpp` |
| 92 | use of undeclared identifier 'clang' | `src/clang/include/clang/Sema/SemaConcept.h:277` | `src/clang/lib/Parse/ParseDecl.cpp` |
| 78 | invalid operands to binary expression ('uint64_t' (aka 'unsigned long') and 'CharUnits') | `src/clang/lib/CodeGen/CGBuilder.h:251` | `src/clang/lib/CodeGen/CGHLSLRuntime.cpp` |
| 5 | expected namespace name | `src/clang/lib/AST/ExprConstShared.h:24` | `src/clang/lib/AST/Interp/EvalEmitter.cpp` |
| 3 | expected namespace name | `src/clang/include/clang/Analysis/RetainSummaryManager.h:30` | `src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountDiagnostics.cpp` |
| 3 | out-of-line declaration of 'createHTMLDiagnosticConsumer' does not match any declaration in namespace 'llvm::ento' | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:31` | `src/clang/lib/StaticAnalyzer/Core/HTMLDiagnostics.cpp` |
| 1 | expected namespace name | `src/clang/lib/Tooling/Syntax/Nodes.cpp:11` | `src/clang/lib/Tooling/Syntax/Nodes.cpp` |

## Stayers by rule

| Rule | This run | Old run |
|---|---|---|
| -:abandoned | 14493 | 13303 |
| S6:pin | 1 | 486 |
| S7:dependent_to_primary | 0 | 377 |
| S7:primary_to_dependent | 0 | 115 |
| PhysicalFriend:physical_friend | 0 | 85 |
| S2:member | 0 | 8 |
| S2:declared_only | 0 | 2 |
| all but `-:abandoned` | 1 | 1073 |
