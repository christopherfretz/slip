# Items that have a renamed class among their subjects

- `StringLiteral_clang`: 3 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 1}
- `Type_clang`: 4 items, {'sema_unknown_typename later error': 2, 'sema_undeclared_var_use later error': 2}
- `ArrayType_clang`: 3 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 1}
- `FunctionType_clang`: 3 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 1}
- `PointerType_clang`: 3 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 1}
- `VectorType_clang`: 3 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 1}
- `BinaryOperator_clang`: 4 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 2}
- `UnaryOperator_clang`: 3 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 1}
- `ConstantExpr_clang`: 3 items, {'place_read_two_ways root': 1, 'sema_unknown_typename later error': 1, 'sema_undeclared_var_use later error': 1}
- `Value_clang`: 0 items, {}

The items of `Type_clang` in full (the others are in `fourth.md`, part 5):

```json
{
 "id": "6e73a7a674c1c547",
 "class": "spelling",
 "kind": "sema_unknown_typename",
 "label": "gap",
 "state": "open",
 "order": 2,
 "after": "9837b67a83c3cdc1",
 "blocks": "not_parsed",
 "readers": {
  "count": 4,
  "first": [
   "src/clang/lib/AST/ItaniumMangle.cpp",
   "src/clang/lib/AST/MicrosoftMangle.cpp",
   "src/clang/lib/AST/TypePrinter.cpp",
   "src/clang/lib/Sema/SemaTemplate.cpp"
  ],
  "witness": "src/clang/lib/AST/MicrosoftMangle.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 25,
  "column": 38
 },
 "uses": 1,
 "used_at": [
  {
   "file": "build/tools/clang/include/clang/AST/TypeNodes.inc",
   "line": 67,
   "column": 1
  }
 ],
 "symbol": null,
 "message": "unknown type name 'PointerType_clang'",
 "entities": [
  {
   "name": "clang::PointerType_clang",
   "kind": "class",
   "key": "5219d55857f0eaff8783646e61abe95902544ed2a68a705ee79fe6e795c2c023",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::Type_clang",
   "kind": "class",
   "key": "7cb64e7d25db51c0099ea70c0c40c1d87d45202ddf059d53a9ba1bf5bf9936b7",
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
  },
  {
   "name": "clang::QualType",
   "kind": "class",
   "key": "a7a6cacd1310a61c260623f706b92308e5eeee13a79780bca601b1a0719ef2bf",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::TypeVisitor",
   "kind": "class_template",
   "key": "e202312255b6eae0afacc597263ac5d5ba716e42a8f6bf78becf39d2e87021f8",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "ccf7c4c452f880c749475fb67e70d9c07c5e6f6e65aa7b9528d159d27fc71d89",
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
  },
  {
   "step": "stay",
   "line": "stay clang::Type_clang",
   "command": null,
   "effect": "clang::Type_clang does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::RecursiveASTVisitor",
   "command": null,
   "effect": "clang::RecursiveASTVisitor does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::QualType",
   "command": null,
   "effect": "clang::QualType does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::TypeVisitor",
   "command": null,
   "effect": "clang::TypeVisitor does not move",
   "workaround": true
  }
 ],
 "report": "class: spelling\nkind: sema_unknown_typename\nplace: src/clang/include/clang/Basic/NodeNames.h:25:38\nwitness: src/clang/lib/AST/MicrosoftMangle.cpp\nsaid: unknown type name 'PointerType_clang'\ntried: `PointerType_clang`, refuted by sema_undeclared_var_use, sema_unknown_typename in src/clang/lib/AST/ExprConstant.cpp, src/clang/lib/AST/ItaniumMangle.cpp, src/clang/lib/AST/MicrosoftMangle.cpp, src/clang/lib/AST/Type.cpp, src/clang/lib/AST/TypePrinter.cpp and 1 more"
}
```

```json
{
 "id": "96ed2e94a089242c",
 "class": "spelling",
 "kind": "sema_undeclared_var_use",
 "label": "gap",
 "state": "open",
 "order": 2,
 "after": "9837b67a83c3cdc1",
 "blocks": "not_parsed",
 "readers": {
  "count": 4,
  "first": [
   "src/clang/lib/AST/ExprConstant.cpp",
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
 "uses": 1,
 "used_at": [
  {
   "file": "build/tools/clang/include/clang/AST/TypeNodes.inc",
   "line": 67,
   "column": 1
  }
 ],
 "symbol": null,
 "message": "use of undeclared identifier 'PointerType_clang'",
 "entities": [
  {
   "name": "clang::PointerType_clang",
   "kind": "class",
   "key": "5219d55857f0eaff8783646e61abe95902544ed2a68a705ee79fe6e795c2c023",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::Type_clang",
   "kind": "class",
   "key": "7cb64e7d25db51c0099ea70c0c40c1d87d45202ddf059d53a9ba1bf5bf9936b7",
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
  },
  {
   "name": "clang::QualType",
   "kind": "class",
   "key": "a7a6cacd1310a61c260623f706b92308e5eeee13a79780bca601b1a0719ef2bf",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::TypeVisitor",
   "kind": "class_template",
   "key": "e202312255b6eae0afacc597263ac5d5ba716e42a8f6bf78becf39d2e87021f8",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "98c86381e0ce92d69c7769df1e0289b57f68c9f1582eb8a0a0aca5f30dd43709",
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
  },
  {
   "step": "stay",
   "line": "stay clang::Type_clang",
   "command": null,
   "effect": "clang::Type_clang does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::RecursiveASTVisitor",
   "command": null,
   "effect": "clang::RecursiveASTVisitor does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::QualType",
   "command": null,
   "effect": "clang::QualType does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::TypeVisitor",
   "command": null,
   "effect": "clang::TypeVisitor does not move",
   "workaround": true
  }
 ],
 "report": "class: spelling\nkind: sema_undeclared_var_use\nplace: src/clang/include/clang/Basic/NodeNames.h:25:38\nwitness: src/clang/lib/AST/ExprConstant.cpp\nsaid: use of undeclared identifier 'PointerType_clang'\ntried: `PointerType_clang`, refuted by sema_undeclared_var_use, sema_unknown_typename in src/clang/lib/AST/ExprConstant.cpp, src/clang/lib/AST/ItaniumMangle.cpp, src/clang/lib/AST/MicrosoftMangle.cpp, src/clang/lib/AST/Type.cpp, src/clang/lib/AST/TypePrinter.cpp and 1 more"
}
```

```json
{
 "id": "8910f3260f62ae29",
 "class": "spelling",
 "kind": "sema_unknown_typename",
 "label": "gap",
 "state": "open",
 "order": 2,
 "after": "9837b67a83c3cdc1",
 "blocks": "not_parsed",
 "readers": {
  "count": 4,
  "first": [
   "src/clang/lib/AST/ItaniumMangle.cpp",
   "src/clang/lib/AST/MicrosoftMangle.cpp",
   "src/clang/lib/AST/TypePrinter.cpp",
   "src/clang/lib/Sema/SemaTemplate.cpp"
  ],
  "witness": "src/clang/lib/AST/MicrosoftMangle.cpp"
 },
 "place": {
  "file": "src/clang/include/clang/Basic/NodeNames.h",
  "line": 26,
  "column": 37
 },
 "uses": 1,
 "used_at": [
  {
   "file": "build/tools/clang/include/clang/AST/TypeNodes.inc",
   "line": 84,
   "column": 1
  }
 ],
 "symbol": null,
 "message": "unknown type name 'VectorType_clang'",
 "entities": [
  {
   "name": "clang::VectorType_clang",
   "kind": "class",
   "key": "14285fbde9445ccc888ff71613f27a643d847747b41b308399ab42df5fef35a5",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::Type_clang",
   "kind": "class",
   "key": "7cb64e7d25db51c0099ea70c0c40c1d87d45202ddf059d53a9ba1bf5bf9936b7",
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
  },
  {
   "name": "clang::QualType",
   "kind": "class",
   "key": "a7a6cacd1310a61c260623f706b92308e5eeee13a79780bca601b1a0719ef2bf",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::TypeVisitor",
   "kind": "class_template",
   "key": "e202312255b6eae0afacc597263ac5d5ba716e42a8f6bf78becf39d2e87021f8",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "6398f60eb6e9eb4172ba8f57ca6cf703f405c18cf7d96600352717dbf82b4647",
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
  },
  {
   "step": "stay",
   "line": "stay clang::Type_clang",
   "command": null,
   "effect": "clang::Type_clang does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::RecursiveASTVisitor",
   "command": null,
   "effect": "clang::RecursiveASTVisitor does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::QualType",
   "command": null,
   "effect": "clang::QualType does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::TypeVisitor",
   "command": null,
   "effect": "clang::TypeVisitor does not move",
   "workaround": true
  }
 ],
 "report": "class: spelling\nkind: sema_unknown_typename\nplace: src/clang/include/clang/Basic/NodeNames.h:26:37\nwitness: src/clang/lib/AST/MicrosoftMangle.cpp\nsaid: unknown type name 'VectorType_clang'\ntried: `VectorType_clang`, refuted by sema_undeclared_var_use, sema_unknown_typename in src/clang/lib/AST/ExprConstant.cpp, src/clang/lib/AST/ItaniumMangle.cpp, src/clang/lib/AST/MicrosoftMangle.cpp, src/clang/lib/AST/Type.cpp, src/clang/lib/AST/TypePrinter.cpp and 1 more"
}
```

```json
{
 "id": "c1fa85f822369490",
 "class": "spelling",
 "kind": "sema_undeclared_var_use",
 "label": "gap",
 "state": "open",
 "order": 2,
 "after": "9837b67a83c3cdc1",
 "blocks": "not_parsed",
 "readers": {
  "count": 4,
  "first": [
   "src/clang/lib/AST/ExprConstant.cpp",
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
 "uses": 1,
 "used_at": [
  {
   "file": "build/tools/clang/include/clang/AST/TypeNodes.inc",
   "line": 84,
   "column": 1
  }
 ],
 "symbol": null,
 "message": "use of undeclared identifier 'VectorType_clang'",
 "entities": [
  {
   "name": "clang::VectorType_clang",
   "kind": "class",
   "key": "14285fbde9445ccc888ff71613f27a643d847747b41b308399ab42df5fef35a5",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::Type_clang",
   "kind": "class",
   "key": "7cb64e7d25db51c0099ea70c0c40c1d87d45202ddf059d53a9ba1bf5bf9936b7",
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
  },
  {
   "name": "clang::QualType",
   "kind": "class",
   "key": "a7a6cacd1310a61c260623f706b92308e5eeee13a79780bca601b1a0719ef2bf",
   "role": "subject",
   "side": "moves",
   "owned": true
  },
  {
   "name": "clang::TypeVisitor",
   "kind": "class_template",
   "key": "e202312255b6eae0afacc597263ac5d5ba716e42a8f6bf78becf39d2e87021f8",
   "role": "subject",
   "side": "moves",
   "owned": true
  }
 ],
 "entities_omitted": 0,
 "evidence": "a908122a98aac294f5cb0bbacf24a1f07f9a9449eaca049acc49cf0c8d531f8f",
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
  },
  {
   "step": "stay",
   "line": "stay clang::Type_clang",
   "command": null,
   "effect": "clang::Type_clang does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::RecursiveASTVisitor",
   "command": null,
   "effect": "clang::RecursiveASTVisitor does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::QualType",
   "command": null,
   "effect": "clang::QualType does not move",
   "workaround": true
  },
  {
   "step": "stay",
   "line": "stay clang::TypeVisitor",
   "command": null,
   "effect": "clang::TypeVisitor does not move",
   "workaround": true
  }
 ],
 "report": "class: spelling\nkind: sema_undeclared_var_use\nplace: src/clang/include/clang/Basic/NodeNames.h:26:37\nwitness: src/clang/lib/AST/ExprConstant.cpp\nsaid: use of undeclared identifier 'VectorType_clang'\ntried: `VectorType_clang`, refuted by sema_undeclared_var_use, sema_unknown_typename in src/clang/lib/AST/ExprConstant.cpp, src/clang/lib/AST/ItaniumMangle.cpp, src/clang/lib/AST/MicrosoftMangle.cpp, src/clang/lib/AST/Type.cpp, src/clang/lib/AST/TypePrinter.cpp and 1 more"
}
```
