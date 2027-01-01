items 6723, roots 1163, conflicts 0, gaps 6723; readers {"total": 1242, "accepted": 500, "not_parsed": 742, "refused": 0, "no_verdict": 0}
owned 14495, proposed 14494, declared stays 0

## Why a digest is unknown (`digest_unknown_reasons`, in full)

| Readers | Rows | Reason |
|---|---|---|
| 742 | 0 | image: UnitHasErrors |

`digest_table`: `{"accepted": {"equal": 24, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 329, "equal_in_core": 0, "different": 0, "unknown": 0}, "refused": {"equal": 147, "equal_in_core": 0, "different": 0, "unknown": 742}}`

## The 25 roots that block most readers

| Readers | Later errors | Root | Place |
|---|---|---|---|
| 117 | 223 | spelling / sema_no_member: `no member named 'clang' in the global namespace` | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410` |
| 6 | 259 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::PointerType_clang needs `::llvm::PointerType_clang`; clang::PointerType_clang needs `PointerType_clang`` | `src/clang/include/clang/Basic/NodeNames.h:25` |
| 6 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryOperator_clang needs `::llvm::BinaryOperator_clang`; clang::BinaryOperator_clang needs `BinaryOperator_clang`` | `src/clang/include/clang/Basic/NodeNames.h:21` |
| 6 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::StringLiteral_clang needs `::llvm::StringLiteral_clang`; clang::StringLiteral_clang needs `StringLiteral_clang`` | `src/clang/include/clang/Basic/NodeNames.h:19` |
| 6 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::UnaryOperator_clang needs `::llvm::UnaryOperator_clang`; clang::UnaryOperator_clang needs `UnaryOperator_clang`` | `src/clang/include/clang/Basic/NodeNames.h:22` |
| 6 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::VectorType_clang needs `::llvm::VectorType_clang`; clang::VectorType_clang needs `VectorType_clang`` | `src/clang/include/clang/Basic/NodeNames.h:26` |
| 5 | 1 | spelling / parse_expected_namespace_name: `expected namespace name` | `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h:11` |
| 5 | 0 | spelling / parse_expected_namespace_name: `expected namespace name` | `src/clang/lib/AST/ExprConstShared.h:24` |
| 4 | 1491 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::WhileStmt needs `::llvm::WhileStmt`; clang::WhileStmt needs `WhileStmt`; clang::WhileStmt stays `WhileStmt`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:24` |
| 4 | 5 | spelling / parse_expected_namespace_name: `expected namespace name` | `src/clang/include/clang/Analysis/RetainSummaryManager.h:30` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::AddrLabelExpr needs `::llvm::AddrLabelExpr`; clang::AddrLabelExpr needs `AddrLabelExpr`; clang::AddrLabelExpr stays `AddrLabelExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:836` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitIndexExpr needs `::llvm::ArrayInitIndexExpr`; clang::ArrayInitIndexExpr stays `ArrayInitIndexExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:830` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitLoopExpr needs `::llvm::ArrayInitLoopExpr`; clang::ArrayInitLoopExpr stays `ArrayInitLoopExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:824` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySectionExpr needs `::llvm::ArraySectionExpr`; clang::ArraySectionExpr stays `ArraySectionExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:818` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySubscriptExpr needs `::llvm::ArraySubscriptExpr`; clang::ArraySubscriptExpr needs `ArraySubscriptExpr`; clang::ArraySubscriptExpr stays `ArraySubscriptExpr`, since a reader declares or pastes the name` | `build/tools/clang/include/clang/AST/StmtNodes.inc:812` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayTypeTraitExpr needs `::llvm::ArrayTypeTraitExpr`; clang::ArrayTypeTraitExpr stays `ArrayTypeTraitExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:806` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::AsTypeExpr needs `::llvm::AsTypeExpr`; clang::AsTypeExpr stays `AsTypeExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:800` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::AtomicExpr needs `::llvm::AtomicExpr`; clang::AtomicExpr needs `AtomicExpr`; clang::AtomicExpr stays `AtomicExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:794` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::AttributedStmt needs `::llvm::AttributedStmt`; clang::AttributedStmt needs `AttributedStmt`; clang::AttributedStmt stays `AttributedStmt`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:866` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryConditionalOperator needs `::llvm::BinaryConditionalOperator`; clang::BinaryConditionalOperator stays `BinaryConditionalOperator`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:852` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::BlockExpr needs `::llvm::BlockExpr`; clang::BlockExpr stays `BlockExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:774` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::BreakStmt needs `::llvm::BreakStmt`; clang::BreakStmt needs `BreakStmt`; clang::BreakStmt stays `BreakStmt`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:1580` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::BuiltinBitCastExpr needs `::llvm::BuiltinBitCastExpr`; clang::BuiltinBitCastExpr stays `BuiltinBitCastExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:588` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CStyleCastExpr needs `::llvm::CStyleCastExpr`; clang::CStyleCastExpr stays `CStyleCastExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:582` |
| 4 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CUDAKernelCallExpr needs `::llvm::CUDAKernelCallExpr`; clang::CUDAKernelCallExpr stays `CUDAKernelCallExpr`, since a reader declares or pastes the name, or finds a local one` | `build/tools/clang/include/clang/AST/StmtNodes.inc:624` |

## One item in full

### 1. 117 readers, `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410`

- gap / spelling / sema_no_member, state open, blocks not_parsed, id `f6c01004e4cab0a3`
- text: no member named 'clang' in the global namespace
- place: `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:410`; used at `src/clang/include/clang/ASTMatchers/ASTMatchers.h:7079`, `src/clang/include/clang/ASTMatchers/ASTMatchers.h:7212`, `src/clang/include/clang/ASTMatchers/ASTMatchers.h:7433`
- entity: `{"name": "clang::ast_matchers::internal::TypeTraversePolymorphicMatcher", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::pointeeLoc", "kind": "variable", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::hasValueTypeLoc", "kind": "variable", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::hasElementTypeLoc", "kind": "variable", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::internal::TypeMatcherhasElementTypeGetter", "kind": "class_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ast_matchers::hasElementType", "kind": "variable", "side": "moves", "role": "near", "owned": true}`
- tried: `{"spelling": "::clang::ast_matchers::internal::                               \\\n      TypeTraversePolymorphicMatcher", "refuted_by": ["sema_no_member"], "readers": {"count": 117, "first": ["src/clang/lib/ASTMatchers/ASTMatchFinder.cpp", "src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp", "src/cla`
- the tool offers: `{"step": "stay", "line": "stay clang::ast_matchers::internal::TypeTraversePolymorphicMatcher", "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::ast_matchers::pointeeLoc", "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::ast_matchers::hasValueTypeLoc", "command": null}`
- first readers: `src/clang/lib/ASTMatchers/ASTMatchFinder.cpp`, `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp`, `src/clang/lib/ASTMatchers/Dynamic/Diagnostics.cpp`

```cpp
   408    };                                                                           \
   409    }                                                                            \
>  410    extern const ::clang::ast_matchers::internal::                               \
   411        TypeTraversePolymorphicMatcher<                                          \
   412            TypeLoc,                                                             \
```

### 2. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:25`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `9837b67a83c3cdc1`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::PointerType_clang needs `::llvm::PointerType_clang`; clang::PointerType_clang needs `PointerType_clang`
- place: `src/clang/include/clang/Basic/NodeNames.h:25`; used at -
- entity: `{"name": "clang::PointerType_clang", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "PointerType_clang", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 5, "first": ["src/clang/lib/AST/ItaniumMangle.cpp", "src/clang/lib/AST/MicrosoftMangle.cpp", "src/clang/lib/AST/Type.cpp", "src/clang/lib/AST/TypePrinter.cpp", "src/clang/lib/Se`
- the tool offers: `{"step": "stay", "line": "stay clang::PointerType_clang", "command": null}`
- first readers: `src/clang/lib/AST/ExprConstant.cpp`, `src/clang/lib/AST/ItaniumMangle.cpp`, `src/clang/lib/AST/MicrosoftMangle.cpp`

```cpp
    23  #define CLANG_NODE_IS_ArrayType ~, ArrayType_clang
    24  #define CLANG_NODE_IS_FunctionType ~, FunctionType_clang
>   25  #define CLANG_NODE_IS_PointerType ~, PointerType_clang
    26  #define CLANG_NODE_IS_VectorType ~, VectorType_clang
    27  #define CLANG_NODE_IS_Type ~, Type_clang
```

### 3. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:21`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `9f8082d91504892a`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryOperator_clang needs `::llvm::BinaryOperator_clang`; clang::BinaryOperator_clang needs `BinaryOperator_clang`
- place: `src/clang/include/clang/Basic/NodeNames.h:21`; used at -
- entity: `{"name": "clang::BinaryOperator_clang", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "BinaryOperator_clang", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 6, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp", "src/cl`
- the tool offers: `{"step": "stay", "line": "stay clang::BinaryOperator_clang", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
    19  #define CLANG_NODE_IS_StringLiteral ~, StringLiteral_clang
    20  #define CLANG_NODE_IS_ConstantExpr ~, ConstantExpr_clang
>   21  #define CLANG_NODE_IS_BinaryOperator ~, BinaryOperator_clang
    22  #define CLANG_NODE_IS_UnaryOperator ~, UnaryOperator_clang
    23  #define CLANG_NODE_IS_ArrayType ~, ArrayType_clang
```

### 4. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:19`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `60f0d9e346f133f1`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::StringLiteral_clang needs `::llvm::StringLiteral_clang`; clang::StringLiteral_clang needs `StringLiteral_clang`
- place: `src/clang/include/clang/Basic/NodeNames.h:19`; used at -
- entity: `{"name": "clang::StringLiteral_clang", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "StringLiteral_clang", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 6, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp", "src/cla`
- the tool offers: `{"step": "stay", "line": "stay clang::StringLiteral_clang", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
    17  #define LLVM_CLANG_BASIC_NODENAMES_H
    18  
>   19  #define CLANG_NODE_IS_StringLiteral ~, StringLiteral_clang
    20  #define CLANG_NODE_IS_ConstantExpr ~, ConstantExpr_clang
    21  #define CLANG_NODE_IS_BinaryOperator ~, BinaryOperator_clang
```

### 5. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:22`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `baab6700b99fa220`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::UnaryOperator_clang needs `::llvm::UnaryOperator_clang`; clang::UnaryOperator_clang needs `UnaryOperator_clang`
- place: `src/clang/include/clang/Basic/NodeNames.h:22`; used at -
- entity: `{"name": "clang::UnaryOperator_clang", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "UnaryOperator_clang", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 6, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp", "src/cla`
- the tool offers: `{"step": "stay", "line": "stay clang::UnaryOperator_clang", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
    20  #define CLANG_NODE_IS_ConstantExpr ~, ConstantExpr_clang
    21  #define CLANG_NODE_IS_BinaryOperator ~, BinaryOperator_clang
>   22  #define CLANG_NODE_IS_UnaryOperator ~, UnaryOperator_clang
    23  #define CLANG_NODE_IS_ArrayType ~, ArrayType_clang
    24  #define CLANG_NODE_IS_FunctionType ~, FunctionType_clang
```

### 6. 6 readers, `src/clang/include/clang/Basic/NodeNames.h:26`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `6321cac99961fe8f`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::VectorType_clang needs `::llvm::VectorType_clang`; clang::VectorType_clang needs `VectorType_clang`
- place: `src/clang/include/clang/Basic/NodeNames.h:26`; used at -
- entity: `{"name": "clang::VectorType_clang", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "VectorType_clang", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 5, "first": ["src/clang/lib/AST/ItaniumMangle.cpp", "src/clang/lib/AST/MicrosoftMangle.cpp", "src/clang/lib/AST/Type.cpp", "src/clang/lib/AST/TypePrinter.cpp", "src/clang/lib/Sem`
- the tool offers: `{"step": "stay", "line": "stay clang::VectorType_clang", "command": null}`
- first readers: `src/clang/lib/AST/ExprConstant.cpp`, `src/clang/lib/AST/ItaniumMangle.cpp`, `src/clang/lib/AST/MicrosoftMangle.cpp`

```cpp
    24  #define CLANG_NODE_IS_FunctionType ~, FunctionType_clang
    25  #define CLANG_NODE_IS_PointerType ~, PointerType_clang
>   26  #define CLANG_NODE_IS_VectorType ~, VectorType_clang
    27  #define CLANG_NODE_IS_Type ~, Type_clang
    28  #define CLANG_NODE_NAME_2(Ignored, Name, ...) Name
```

### 7. 5 readers, `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h:11`

- gap / spelling / parse_expected_namespace_name, state open, blocks not_parsed, id `73ad242c20450158`
- text: expected namespace name
- place: `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCommon.h:11`; used at -
- entity: `{"name": null, "kind": null, "side": "unknown", "role": "subject", "owned": null}`
- tried: `{"spelling": "clang", "refuted_by": ["parse_expected_namespace_name"], "readers": {"count": 5, "first": ["src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksBinaryOperator.cpp", "src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCallExpr.cpp", "src/clang/unittests/Tooling/Recu`
- first readers: `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksBinaryOperator.cpp`, `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCallExpr.cpp`, `src/clang/unittests/Tooling/RecursiveASTVisitorTests/CallbacksCompoundAssignOperator.cpp`

```cpp
     9  #include "TestVisitor.h"
    10  
>   11  using namespace clang;
    12  
    13  namespace {
```

### 8. 5 readers, `src/clang/lib/AST/ExprConstShared.h:24`

- gap / spelling / parse_expected_namespace_name, state open, blocks not_parsed, id `3549834824993575`
- text: expected namespace name
- place: `src/clang/lib/AST/ExprConstShared.h:24`; used at -
- entity: `{"name": null, "kind": null, "side": "unknown", "role": "subject", "owned": null}`
- tried: `{"spelling": "clang", "refuted_by": ["parse_expected_namespace_name"], "readers": {"count": 5, "first": ["src/clang/lib/AST/ExprConstant.cpp", "src/clang/lib/AST/Interp/Context.cpp", "src/clang/lib/AST/Interp/EvalEmitter.cpp", "src/clang/lib/AST/Interp/Interp.cpp", "src/clang/lib/AST/Interp/InterpBu`
- first readers: `src/clang/lib/AST/ExprConstant.cpp`, `src/clang/lib/AST/Interp/Context.cpp`, `src/clang/lib/AST/Interp/EvalEmitter.cpp`

```cpp
    22  class LangOptions;
    23  } // namespace clang
>   24  using namespace clang;
    25  /// Values returned by __builtin_classify_type, chosen to match the values
    26  /// produced by GCC's builtin.
```

### 9. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:24`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `97360cd8f303ca89`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::WhileStmt needs `::llvm::WhileStmt`; clang::WhileStmt needs `WhileStmt`; clang::WhileStmt stays `WhileStmt`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:24`; used at -
- entity: `{"name": "clang::WhileStmt", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "WhileStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::WhileStmt", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
    22  #  define WHILESTMT(Type, Base) STMT(Type, Base)
    23  #endif
>   24  WHILESTMT(WhileStmt, Stmt)
    25  #undef WHILESTMT
    26  
```

### 10. 4 readers, `src/clang/include/clang/Analysis/RetainSummaryManager.h:30`

- gap / spelling / parse_expected_namespace_name, state open, blocks not_parsed, id `4aee3e490c9b4313`
- text: expected namespace name
- place: `src/clang/include/clang/Analysis/RetainSummaryManager.h:30`; used at -
- entity: `{"name": null, "kind": null, "side": "unknown", "role": "subject", "owned": null}`
- entity: `{"name": "clang::ast_matchers::internal::TypeMatcherhasElementTypeGetter", "kind": "class_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ast_matchers::hasElementType", "kind": "variable", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ast_matchers::hasElementTypeLoc", "kind": "variable", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ast_matchers::internal::TypeLocMatcherhasElementTypeGetter", "kind": "class_template", "side": "moves", "role": "near", "owned": true}`
- tried: `{"spelling": "clang", "refuted_by": ["parse_expected_namespace_name"], "readers": {"count": 4, "first": ["src/clang/lib/ARCMigrate/ObjCMT.cpp", "src/clang/lib/Analysis/RetainSummaryManager.cpp", "src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountChecker.cpp", "src/clang/lib/StaticA`
- first readers: `src/clang/lib/ARCMigrate/ObjCMT.cpp`, `src/clang/lib/Analysis/RetainSummaryManager.cpp`, `src/clang/lib/StaticAnalyzer/Checkers/RetainCountChecker/RetainCountChecker.cpp`

```cpp
    28  #include <optional>
    29  
>   30  using namespace clang;
    31  
    32  namespace clang {
```

### 11. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:836`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `2ed16ab8b2e55249`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::AddrLabelExpr needs `::llvm::AddrLabelExpr`; clang::AddrLabelExpr needs `AddrLabelExpr`; clang::AddrLabelExpr stays `AddrLabelExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:836`; used at -
- entity: `{"name": "clang::AddrLabelExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "AddrLabelExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::AddrLabelExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   834  #  define ADDRLABELEXPR(Type, Base) EXPR(Type, Base)
   835  #endif
>  836  ADDRLABELEXPR(AddrLabelExpr, Expr)
   837  #undef ADDRLABELEXPR
   838  
```

### 12. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:830`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `34ec30367745a315`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitIndexExpr needs `::llvm::ArrayInitIndexExpr`; clang::ArrayInitIndexExpr stays `ArrayInitIndexExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:830`; used at -
- entity: `{"name": "clang::ArrayInitIndexExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "ArrayInitIndexExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::ArrayInitIndexExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   828  #  define ARRAYINITINDEXEXPR(Type, Base) EXPR(Type, Base)
   829  #endif
>  830  ARRAYINITINDEXEXPR(ArrayInitIndexExpr, Expr)
   831  #undef ARRAYINITINDEXEXPR
   832  
```

### 13. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:824`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `fd437c1c46cbbb60`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayInitLoopExpr needs `::llvm::ArrayInitLoopExpr`; clang::ArrayInitLoopExpr stays `ArrayInitLoopExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:824`; used at -
- entity: `{"name": "clang::ArrayInitLoopExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "ArrayInitLoopExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::ArrayInitLoopExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   822  #  define ARRAYINITLOOPEXPR(Type, Base) EXPR(Type, Base)
   823  #endif
>  824  ARRAYINITLOOPEXPR(ArrayInitLoopExpr, Expr)
   825  #undef ARRAYINITLOOPEXPR
   826  
```

### 14. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:818`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `bcc6c2f871f26a57`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySectionExpr needs `::llvm::ArraySectionExpr`; clang::ArraySectionExpr stays `ArraySectionExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:818`; used at -
- entity: `{"name": "clang::ArraySectionExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "ArraySectionExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::ArraySectionExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   816  #  define ARRAYSECTIONEXPR(Type, Base) EXPR(Type, Base)
   817  #endif
>  818  ARRAYSECTIONEXPR(ArraySectionExpr, Expr)
   819  #undef ARRAYSECTIONEXPR
   820  
```

### 15. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:812`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `f6a579a1a32a0495`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySubscriptExpr needs `::llvm::ArraySubscriptExpr`; clang::ArraySubscriptExpr needs `ArraySubscriptExpr`; clang::ArraySubscriptExpr stays `ArraySubscriptExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:812`; used at -
- entity: `{"name": "clang::ArraySubscriptExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "ArraySubscriptExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::ArraySubscriptExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   810  #  define ARRAYSUBSCRIPTEXPR(Type, Base) EXPR(Type, Base)
   811  #endif
>  812  ARRAYSUBSCRIPTEXPR(ArraySubscriptExpr, Expr)
   813  #undef ARRAYSUBSCRIPTEXPR
   814  
```

### 16. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:806`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `ba9b1b4819baa8b1`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArrayTypeTraitExpr needs `::llvm::ArrayTypeTraitExpr`; clang::ArrayTypeTraitExpr stays `ArrayTypeTraitExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:806`; used at -
- entity: `{"name": "clang::ArrayTypeTraitExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "ArrayTypeTraitExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::ArrayTypeTraitExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   804  #  define ARRAYTYPETRAITEXPR(Type, Base) EXPR(Type, Base)
   805  #endif
>  806  ARRAYTYPETRAITEXPR(ArrayTypeTraitExpr, Expr)
   807  #undef ARRAYTYPETRAITEXPR
   808  
```

### 17. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:800`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `b68f4b8317dc41ef`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::AsTypeExpr needs `::llvm::AsTypeExpr`; clang::AsTypeExpr stays `AsTypeExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:800`; used at -
- entity: `{"name": "clang::AsTypeExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "AsTypeExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::AsTypeExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   798  #  define ASTYPEEXPR(Type, Base) EXPR(Type, Base)
   799  #endif
>  800  ASTYPEEXPR(AsTypeExpr, Expr)
   801  #undef ASTYPEEXPR
   802  
```

### 18. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:794`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `8a1ef049c4346190`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::AtomicExpr needs `::llvm::AtomicExpr`; clang::AtomicExpr needs `AtomicExpr`; clang::AtomicExpr stays `AtomicExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:794`; used at -
- entity: `{"name": "clang::AtomicExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "AtomicExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::AtomicExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   792  #  define ATOMICEXPR(Type, Base) EXPR(Type, Base)
   793  #endif
>  794  ATOMICEXPR(AtomicExpr, Expr)
   795  #undef ATOMICEXPR
   796  
```

### 19. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:866`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `6dbf4e7c05e0b725`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::AttributedStmt needs `::llvm::AttributedStmt`; clang::AttributedStmt needs `AttributedStmt`; clang::AttributedStmt stays `AttributedStmt`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:866`; used at -
- entity: `{"name": "clang::AttributedStmt", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "AttributedStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::AttributedStmt", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   864  #  define ATTRIBUTEDSTMT(Type, Base) VALUESTMT(Type, Base)
   865  #endif
>  866  ATTRIBUTEDSTMT(AttributedStmt, ValueStmt)
   867  #undef ATTRIBUTEDSTMT
   868  
```

### 20. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:852`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `31a632212117b522`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryConditionalOperator needs `::llvm::BinaryConditionalOperator`; clang::BinaryConditionalOperator stays `BinaryConditionalOperator`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:852`; used at -
- entity: `{"name": "clang::BinaryConditionalOperator", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "BinaryConditionalOperator", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::BinaryConditionalOperator", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   850  #  define BINARYCONDITIONALOPERATOR(Type, Base) ABSTRACTCONDITIONALOPERATOR(Type, Base)
   851  #endif
>  852  BINARYCONDITIONALOPERATOR(BinaryConditionalOperator, AbstractConditionalOperator)
   853  #undef BINARYCONDITIONALOPERATOR
   854  
```

### 21. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:774`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `85528f6abf3ffc3a`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::BlockExpr needs `::llvm::BlockExpr`; clang::BlockExpr stays `BlockExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:774`; used at -
- entity: `{"name": "clang::BlockExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "BlockExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::BlockExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   772  #  define BLOCKEXPR(Type, Base) EXPR(Type, Base)
   773  #endif
>  774  BLOCKEXPR(BlockExpr, Expr)
   775  #undef BLOCKEXPR
   776  
```

### 22. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:1580`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `1e8c17cb6993d131`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::BreakStmt needs `::llvm::BreakStmt`; clang::BreakStmt needs `BreakStmt`; clang::BreakStmt stays `BreakStmt`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:1580`; used at -
- entity: `{"name": "clang::BreakStmt", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "BreakStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::BreakStmt", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
  1578  #  define BREAKSTMT(Type, Base) STMT(Type, Base)
  1579  #endif
> 1580  BREAKSTMT(BreakStmt, Stmt)
  1581  #undef BREAKSTMT
  1582  
```

### 23. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:588`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `54959d7fb1253517`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::BuiltinBitCastExpr needs `::llvm::BuiltinBitCastExpr`; clang::BuiltinBitCastExpr stays `BuiltinBitCastExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:588`; used at -
- entity: `{"name": "clang::BuiltinBitCastExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "BuiltinBitCastExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::BuiltinBitCastExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   586  #  define BUILTINBITCASTEXPR(Type, Base) EXPLICITCASTEXPR(Type, Base)
   587  #endif
>  588  BUILTINBITCASTEXPR(BuiltinBitCastExpr, ExplicitCastExpr)
   589  #undef BUILTINBITCASTEXPR
   590  
```

### 24. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:582`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `33fa06d6510c6ab4`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CStyleCastExpr needs `::llvm::CStyleCastExpr`; clang::CStyleCastExpr stays `CStyleCastExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:582`; used at -
- entity: `{"name": "clang::CStyleCastExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "CStyleCastExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::CStyleCastExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   580  #  define CSTYLECASTEXPR(Type, Base) EXPLICITCASTEXPR(Type, Base)
   581  #endif
>  582  CSTYLECASTEXPR(CStyleCastExpr, ExplicitCastExpr)
   583  #undef CSTYLECASTEXPR
   584  
```

### 25. 4 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:624`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `68bbfe05488c4569`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CUDAKernelCallExpr needs `::llvm::CUDAKernelCallExpr`; clang::CUDAKernelCallExpr stays `CUDAKernelCallExpr`, since a reader declares or pastes the name, or finds a local one
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:624`; used at -
- entity: `{"name": "clang::CUDAKernelCallExpr", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "CUDAKernelCallExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"], "readers": {"count": 4, "first": ["src/clang/lib/AST/ASTStructuralEquivalence.cpp", "src/clang/lib/AST/Stmt.cpp", "src/clang/lib/AST/StmtPrinter.cpp", "src/clang/lib/AST/StmtProfile.cpp"]}}`
- the tool offers: `{"step": "stay", "line": "stay clang::CUDAKernelCallExpr", "command": null}`
- first readers: `src/clang/lib/AST/ASTStructuralEquivalence.cpp`, `src/clang/lib/AST/Stmt.cpp`, `src/clang/lib/AST/StmtPrinter.cpp`

```cpp
   622  #  define CUDAKERNELCALLEXPR(Type, Base) CALLEXPR(Type, Base)
   623  #endif
>  624  CUDAKERNELCALLEXPR(CUDAKernelCallExpr, CallExpr)
   625  #undef CUDAKERNELCALLEXPR
   626  
```

## The roots of the two sections, looked for on this list

| Root of a section | As a root here: items, most readers | As a later error here: items | Places here |
|---|---|---|---|
| unknown type name 'StringRef' | 0, 0 | 0 | - |
| 'BO_PtrMemD' | 0, 0 | 1 | `src/clang/include/clang/AST/OperationKinds.def:376` |
| bitmask enumerators at DependenceFlags.h:148 | 0, 0 | 0 | - |
| bitmask enumerators at TargetInfo.h:979 | 0, 0 | 0 | - |
| NUM_BUILTIN_DRIVER_DIAGNOSTICS | 0, 0 | 0 | - |
| unknown type name 'CheckerManager' | 0, 0 | 18 | `src/clang/lib/StaticAnalyzer/Checkers/CStringChecker.cpp:2845`, `src/clang/lib/StaticAnalyzer/Checkers/CStringChecker.cpp:2851`, `src/clang/lib/StaticAnalyzer/Checkers/CheckSecuritySyntaxOnly.cpp:1094`, `src/clang/lib/StaticAnalyzer/Checkers/CheckSecuritySyntaxOnly.cpp:1100` |
| 'notInSafeBufferOptOut' | 0, 0 | 0 | - |
| 'ento' is ambiguous | 0, 0 | 0 | - |
| 'diag' is ambiguous | 0, 0 | 0 | - |
| SolverTest | 0, 0 | 1 | `src/clang/unittests/Analysis/FlowSensitive/WatchedLiteralsSolverTest.cpp:22` |
| StayInUnnamedNamespace | 0, 0 | 0 | - |
| clang::format and llvm::format | 0, 0 | 0 | - |

## The stayers

movers 0, stayers 14495
- by_rule: {"-:abandoned": 14494, "S6:pin": 1}
- by_class: null

| Entities | Rule | Class | First names |
|---|---|---|---|
| 14494 | -:abandoned | None | `clang::(anonymous enum)`, `clang::(anonymous enum)`, `clang::(anonymous enum)`, `clang::(anonymous enum)` |
| 1 | S6:pin | hold:unwritten_opening:stay_not_honoured | `clang::dataflow::test::SolverTest` |
