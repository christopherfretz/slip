items 16227, roots 877, conflicts 48, gaps 16179; readers {"total": 1236, "accepted": 69, "not_parsed": 1163, "refused": 4, "no_verdict": 0}
owned 14485, proposed 13755, declared stays 0

## Why a digest is unknown (`digest_unknown_reasons`, in full)

| Readers | Rows | Reason |
|---|---|---|
| 1163 | 0 | image: UnitHasErrors |
| 1 | 0 | source: the front end refuses the move of the plan: StayInUnnamedNamespace: `clang::comments::(anonymous namespace)::Commands`, at build/tools/clang/include/clang/AST/CommentCommandInfo.inc:11 |

`digest_table`: `{"accepted": {"equal": 16, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 51, "equal_in_core": 0, "different": 0, "unknown": 1}, "refused": {"equal": 5, "equal_in_core": 0, "different": 0, "unknown": 1163}}`

## The 25 roots that block most readers

| Readers | Later errors | Root | Place |
|---|---|---|---|
| 862 | 7947 | spelling / sema_invalid_operands: `invalid operands to binary expression ('const SourceLocation' and 'SourceLocation')` | `src/clang/include/clang/AST/Decl.h:526` |
| 808 | 4 | spelling / sema_undeclared_var_use: `use of undeclared identifier 'dyn_cast'` | `src/clang/include/clang/AST/Type.h:8524` |
| 806 | 59 | spelling / sema_invalid_operands: `invalid operands to binary expression ('const clang::SourceLocation' and 'const clang::SourceLocation')` | `/usr/include/c++/13/bits/stl_algobase.h:238` |
| 707 | 229 | spelling / sema_invalid_operands: `invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation')` | `src/clang/include/clang/Basic/SourceManager.h:1232` |
| 517 | 7 | collision/declaration / sema_redefinition: `redefinition of 'isASCII'` | `src/clang/include/clang/Basic/CharInfo.h:41` |
| 470 | 160 | collision/declaration / sema_redefinition: `redefinition of 'TargetOptions'` | `src/clang/include/clang/Basic/TargetOptions.h:26` |
| 105 | 624 | collision/declaration / sema_redefinition_different_kind: `redefinition of 'CallingConv' as different kind of symbol` | `src/clang/include/clang/Basic/Specifiers.h:275` |
| 78 | 614 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::Expr needs `::clang::Expr`; clang::Expr needs `Expr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:40` |
| 72 | 1 | collision/declaration / sema_redefinition_different_kind: `redefinition of 'format' as different kind of symbol` | `src/clang/include/clang/Format/Format.h:33` |
| 59 | 211 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::LabelStmt needs `::clang::LabelStmt`; clang::LabelStmt needs `LabelStmt`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:34` |
| 59 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::AddrLabelExpr needs `::clang::AddrLabelExpr`; clang::AddrLabelExpr needs `AddrLabelExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:836` |
| 58 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CompoundStmt needs `::clang::CompoundStmt`; clang::CompoundStmt needs `CompoundStmt`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:1550` |
| 58 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::StringLiteral needs `::clang::StringLiteral`; clang::StringLiteral needs `StringLiteral`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:86` |
| 49 | 1319 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::WhileStmt needs `::clang::WhileStmt`; clang::WhileStmt needs `WhileStmt`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:24` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySubscriptExpr needs `::clang::ArraySubscriptExpr`; clang::ArraySubscriptExpr needs `ArraySubscriptExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:812` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::AtomicExpr needs `::clang::AtomicExpr`; clang::AtomicExpr needs `AtomicExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:794` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::AttributedStmt needs `::clang::AttributedStmt`; clang::AttributedStmt needs `AttributedStmt`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:866` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryOperator needs `::clang::BinaryOperator`; clang::BinaryOperator needs `BinaryOperator`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:780` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::BreakStmt needs `::clang::BreakStmt`; clang::BreakStmt needs `BreakStmt`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:1580` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXBoolLiteralExpr needs `::clang::CXXBoolLiteralExpr`; clang::CXXBoolLiteralExpr needs `CXXBoolLiteralExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:762` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXConstructExpr needs `::clang::CXXConstructExpr`; clang::CXXConstructExpr needs `CXXConstructExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:748` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDefaultArgExpr needs `::clang::CXXDefaultArgExpr`; clang::CXXDefaultArgExpr needs `CXXDefaultArgExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:742` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDefaultInitExpr needs `::clang::CXXDefaultInitExpr`; clang::CXXDefaultInitExpr needs `CXXDefaultInitExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:736` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDeleteExpr needs `::clang::CXXDeleteExpr`; clang::CXXDeleteExpr needs `CXXDeleteExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:730` |
| 49 | 0 | spelling / place_read_two_ways: `one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDependentScopeMemberExpr needs `::clang::CXXDependentScopeMemberExpr`; clang::CXXDependentScopeMemberExpr needs `CXXDependentScopeMemberExpr`` | `build/tools/clang/include/clang/AST/StmtNodes.inc:724` |

## One item in full

### 1. 862 readers, `src/clang/include/clang/AST/Decl.h:526`

- gap / spelling / sema_invalid_operands, state open, blocks not_parsed, id `77ce14b04492b44a`
- text: invalid operands to binary expression ('const SourceLocation' and 'SourceLocation')
- place: `src/clang/include/clang/AST/Decl.h:526`; used at -
- entity: `{"name": "clang::getFunctionExtInfo(const clang::Type &)", "kind": "function", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::SyncScope", "kind": "enumeration", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::TargetOptions", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::BuiltinTypeLoc", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::CodeGen::CodeGenTypeCache", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::CodeGen::ABIInfo", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- tried: `{"spelling": "!", "refuted_by": ["sema_invalid_operands"]}`
- first readers: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`, `src/clang/examples/Attribute/Attribute.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`

```cpp
   524    void setStmt(LabelStmt *T) { TheStmt = T; }
   525  
>  526    bool isGnuLocal() const { return LocStart != getLocation(); }
   527    void setLocStart(SourceLocation L) { LocStart = L; }
   528  
```

### 2. 808 readers, `src/clang/include/clang/AST/Type.h:8524`

- gap / spelling / sema_undeclared_var_use, state open, blocks not_parsed, id `9c0507cbb0ce5a2a`
- text: use of undeclared identifier 'dyn_cast'
- place: `src/clang/include/clang/AST/Type.h:8524`; used at -
- entity: `{"name": "clang::getFunctionExtInfo(const clang::Type &)", "kind": "function", "side": "moves", "role": "near", "owned": true}`
- tried: `{"spelling": "d", "refuted_by": ["sema_not_found_by_two_phase_lookup", "sema_undeclared_var_use"]}`
- first readers: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`, `src/clang/examples/Attribute/Attribute.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`

```cpp
  8522  
  8523    // If this is directly a T type, return it.
> 8524    if (const auto *Ty = dyn_cast<T>(this))
  8525      return Ty;
  8526  
```

### 3. 806 readers, `/usr/include/c++/13/bits/stl_algobase.h:238`

- gap / spelling / sema_invalid_operands, state open, blocks not_parsed, id `09b02f5ffcef6a86`
- text: invalid operands to binary expression ('const clang::SourceLocation' and 'const clang::SourceLocation')
- place: `/usr/include/c++/13/bits/stl_algobase.h:238`; used at -
- entity: `{"name": "clang::BuiltinTypeLoc", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- tried: `{"spelling": "<", "refuted_by": ["sema_invalid_operands"]}`
- first readers: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`, `src/clang/examples/Attribute/Attribute.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`

```cpp
   236        __glibcxx_function_requires(_LessThanComparableConcept<_Tp>)
   237        //return __b < __a ? __b : __a;
>  238        if (__b < __a)
   239  	return __b;
   240        return __a;
```

### 4. 707 readers, `src/clang/include/clang/Basic/SourceManager.h:1232`

- gap / spelling / sema_invalid_operands, state open, blocks not_parsed, id `4b9cbfdf054c9b21`
- text: invalid operands to binary expression ('::clang::SourceLocation' and '::clang::SourceLocation')
- place: `src/clang/include/clang/Basic/SourceManager.h:1232`; used at -
- entity: `{"name": "clang::getFunctionExtInfo(const clang::Type &)", "kind": "function", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::edit::EditedSource", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::TargetOptions", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::isASCII(char)", "kind": "function", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::BuiltinTypeLoc", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::detail::MacroExpansionRangeRecorder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- tried: `{"spelling": "=", "refuted_by": ["sema_invalid_operands"]}`
- first readers: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`, `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`

```cpp
  1230    CharSourceRange getExpansionRange(CharSourceRange Range) const {
  1231      CharSourceRange Expansion = getExpansionRange(Range.getAsRange());
> 1232      if (Expansion.getEnd() == Range.getEnd())
  1233        Expansion.setTokenRange(Range.isTokenRange());
  1234      return Expansion;
```

### 5. 517 readers, `src/clang/include/clang/Basic/CharInfo.h:41`

- conflict / collision/declaration / sema_redefinition, state open, blocks not_parsed, id `8b247476f9ef9d14`
- text: redefinition of 'isASCII'
- place: `src/clang/include/clang/Basic/CharInfo.h:41`; used at -
- entity: `{"name": "clang::isASCII(char)", "kind": "function", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "llvm::isASCII(char)", "kind": "function", "side": "read_only", "role": "other", "owned": null}`
- the tool offers: `{"step": "rename", "line": "rename clang::isASCII isASCII_clang function", "command": "slip rename --from clang::isASCII --to isASCII_clang --kind function --free-in llvm --db OUT/section.json --owned src/clang/lib/AST --owned src/clang/include/clang/AST --owned src/clang/unittests/AST --owned src/c`
- the tool offers: `{"step": "stay", "line": "stay clang::isASCII(char)", "command": null}`
- first readers: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`, `src/clang/examples/Attribute/Attribute.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`

```cpp
    39  
    40  /// Returns true if a byte is an ASCII character.
>   41  LLVM_READNONE inline bool isASCII(char c) {
    42    return static_cast<unsigned char>(c) <= 127;
    43  }
```

### 6. 470 readers, `src/clang/include/clang/Basic/TargetOptions.h:26`

- conflict / collision/declaration / sema_redefinition, state open, blocks not_parsed, id `4000e2b98855c828`
- text: redefinition of 'TargetOptions'
- place: `src/clang/include/clang/Basic/TargetOptions.h:26`; used at -
- entity: `{"name": "clang::TargetOptions", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "llvm::TargetOptions", "kind": "class", "side": "read_only", "role": "other", "owned": null}`
- the tool offers: `{"step": "rename", "line": "rename clang::TargetOptions TargetOptions_clang class", "command": "slip rename --from clang::TargetOptions --to TargetOptions_clang --kind class --free-in llvm --db OUT/section.json --owned src/clang/lib/AST --owned src/clang/include/clang/AST --owned src/clang/unittests`
- the tool offers: `{"step": "stay", "line": "stay clang::TargetOptions", "command": null}`
- first readers: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`, `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`

```cpp
    24  
    25  /// Options for controlling the target.
>   26  class TargetOptions {
    27  public:
    28    /// The name of the target triple to compile for.
```

### 7. 105 readers, `src/clang/include/clang/Basic/Specifiers.h:275`

- conflict / collision/declaration / sema_redefinition_different_kind, state open, blocks not_parsed, id `a25052979e3c5c2b`
- text: redefinition of 'CallingConv' as different kind of symbol
- place: `src/clang/include/clang/Basic/Specifiers.h:275`; used at -
- entity: `{"name": "clang::CallingConv", "kind": "enumeration", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "llvm::CallingConv", "kind": "namespace", "side": "read_only", "role": "other", "owned": null}`
- entity: `{"name": "clang::SyncScope", "kind": "enumeration", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::CodeGen::CodeGenTypeCache", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- the tool offers: `{"step": "stay", "line": "stay clang::CallingConv", "command": null}`
- first readers: `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`, `src/clang/lib/AST/ASTContext.cpp`, `src/clang/lib/CodeGen/ABIInfo.cpp`

```cpp
   273  
   274    /// CallingConv - Specifies the calling convention that a function uses.
>  275    enum CallingConv {
   276      CC_C,                 // __attribute__((cdecl))
   277      CC_X86StdCall,        // __attribute__((stdcall))
```

### 8. 78 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:40`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `0d65e86500f53007`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::Expr needs `::clang::Expr`; clang::Expr needs `Expr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:40`; used at -
- entity: `{"name": "clang::Expr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "Expr", "refuted_by": ["sema_undeclared_var_use"]}`
- first readers: `src/clang/lib/ARCMigrate/TransEmptyStatementsAndDealloc.cpp`, `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`

```cpp
    38  #  define EXPR(Type, Base) VALUESTMT(Type, Base)
    39  #endif
>   40  ABSTRACT_STMT(EXPR(Expr, ValueStmt))
    41  #ifndef VAARGEXPR
    42  #  define VAARGEXPR(Type, Base) EXPR(Type, Base)
```

### 9. 72 readers, `src/clang/include/clang/Format/Format.h:33`

- conflict / collision/declaration / sema_redefinition_different_kind, state open, blocks not_parsed, id `bac8e4d328f5e571`
- text: redefinition of 'format' as different kind of symbol
- place: `src/clang/include/clang/Format/Format.h:33`; used at -
- entity: `{"name": "clang::format", "kind": "namespace", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "llvm::format", "kind": "function_template", "side": "read_only", "role": "other", "owned": null}`
- entity: `{"name": "clang::isASCII(char)", "kind": "function", "side": "moves", "role": "near", "owned": true}`
- the tool offers: `{"step": "rename", "line": null, "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::format::*", "command": null}`
- first readers: `src/clang/lib/Format/AffectedRangeManager.cpp`, `src/clang/lib/Format/BreakableToken.cpp`, `src/clang/lib/Format/DefinitionBlockSeparator.cpp`

```cpp
    31  
    32  namespace clang {
>   33  namespace format {
    34  
    35  enum class ParseError {
```

### 10. 59 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:34`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `df4e07b57a744128`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::LabelStmt needs `::clang::LabelStmt`; clang::LabelStmt needs `LabelStmt`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:34`; used at -
- entity: `{"name": "clang::LabelStmt", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "LabelStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
    32  #  define LABELSTMT(Type, Base) VALUESTMT(Type, Base)
    33  #endif
>   34  LABELSTMT(LabelStmt, ValueStmt)
    35  #undef LABELSTMT
    36  
```

### 11. 59 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:836`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `2ed16ab8b2e55249`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::AddrLabelExpr needs `::clang::AddrLabelExpr`; clang::AddrLabelExpr needs `AddrLabelExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:836`; used at -
- entity: `{"name": "clang::AddrLabelExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "AddrLabelExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   834  #  define ADDRLABELEXPR(Type, Base) EXPR(Type, Base)
   835  #endif
>  836  ADDRLABELEXPR(AddrLabelExpr, Expr)
   837  #undef ADDRLABELEXPR
   838  
```

### 12. 58 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:1550`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `1bd19f63e53ae7d6`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CompoundStmt needs `::clang::CompoundStmt`; clang::CompoundStmt needs `CompoundStmt`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:1550`; used at -
- entity: `{"name": "clang::CompoundStmt", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "CompoundStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
  1548  #  define COMPOUNDSTMT(Type, Base) STMT(Type, Base)
  1549  #endif
> 1550  COMPOUNDSTMT(CompoundStmt, Stmt)
  1551  #undef COMPOUNDSTMT
  1552  
```

### 13. 58 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:86`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `a5aa8531b982c441`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::StringLiteral needs `::clang::StringLiteral`; clang::StringLiteral needs `StringLiteral`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:86`; used at -
- entity: `{"name": "clang::StringLiteral", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
    84  #  define STRINGLITERAL(Type, Base) EXPR(Type, Base)
    85  #endif
>   86  STRINGLITERAL(StringLiteral, Expr)
    87  #undef STRINGLITERAL
    88  
```

### 14. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:24`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `97360cd8f303ca89`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::WhileStmt needs `::clang::WhileStmt`; clang::WhileStmt needs `WhileStmt`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:24`; used at -
- entity: `{"name": "clang::WhileStmt", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "WhileStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
    22  #  define WHILESTMT(Type, Base) STMT(Type, Base)
    23  #endif
>   24  WHILESTMT(WhileStmt, Stmt)
    25  #undef WHILESTMT
    26  
```

### 15. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:812`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `f6a579a1a32a0495`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::ArraySubscriptExpr needs `::clang::ArraySubscriptExpr`; clang::ArraySubscriptExpr needs `ArraySubscriptExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:812`; used at -
- entity: `{"name": "clang::ArraySubscriptExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "ArraySubscriptExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   810  #  define ARRAYSUBSCRIPTEXPR(Type, Base) EXPR(Type, Base)
   811  #endif
>  812  ARRAYSUBSCRIPTEXPR(ArraySubscriptExpr, Expr)
   813  #undef ARRAYSUBSCRIPTEXPR
   814  
```

### 16. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:794`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `8a1ef049c4346190`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::AtomicExpr needs `::clang::AtomicExpr`; clang::AtomicExpr needs `AtomicExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:794`; used at -
- entity: `{"name": "clang::AtomicExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "AtomicExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   792  #  define ATOMICEXPR(Type, Base) EXPR(Type, Base)
   793  #endif
>  794  ATOMICEXPR(AtomicExpr, Expr)
   795  #undef ATOMICEXPR
   796  
```

### 17. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:866`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `6dbf4e7c05e0b725`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::AttributedStmt needs `::clang::AttributedStmt`; clang::AttributedStmt needs `AttributedStmt`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:866`; used at -
- entity: `{"name": "clang::AttributedStmt", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "AttributedStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   864  #  define ATTRIBUTEDSTMT(Type, Base) VALUESTMT(Type, Base)
   865  #endif
>  866  ATTRIBUTEDSTMT(AttributedStmt, ValueStmt)
   867  #undef ATTRIBUTEDSTMT
   868  
```

### 18. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:780`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `21c82e72ef6172be`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::BinaryOperator needs `::clang::BinaryOperator`; clang::BinaryOperator needs `BinaryOperator`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:780`; used at -
- entity: `{"name": "clang::BinaryOperator", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "BinaryOperator", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   778  #  define BINARYOPERATOR(Type, Base) EXPR(Type, Base)
   779  #endif
>  780  BINARYOPERATOR(BinaryOperator, Expr)
   781  #ifndef COMPOUNDASSIGNOPERATOR
   782  #  define COMPOUNDASSIGNOPERATOR(Type, Base) BINARYOPERATOR(Type, Base)
```

### 19. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:1580`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `1e8c17cb6993d131`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::BreakStmt needs `::clang::BreakStmt`; clang::BreakStmt needs `BreakStmt`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:1580`; used at -
- entity: `{"name": "clang::BreakStmt", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "BreakStmt", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
  1578  #  define BREAKSTMT(Type, Base) STMT(Type, Base)
  1579  #endif
> 1580  BREAKSTMT(BreakStmt, Stmt)
  1581  #undef BREAKSTMT
  1582  
```

### 20. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:762`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `2381d00ae48e44d4`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXBoolLiteralExpr needs `::clang::CXXBoolLiteralExpr`; clang::CXXBoolLiteralExpr needs `CXXBoolLiteralExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:762`; used at -
- entity: `{"name": "clang::CXXBoolLiteralExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "CXXBoolLiteralExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   760  #  define CXXBOOLLITERALEXPR(Type, Base) EXPR(Type, Base)
   761  #endif
>  762  CXXBOOLLITERALEXPR(CXXBoolLiteralExpr, Expr)
   763  #undef CXXBOOLLITERALEXPR
   764  
```

### 21. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:748`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `4bd83d0a9c189bc2`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXConstructExpr needs `::clang::CXXConstructExpr`; clang::CXXConstructExpr needs `CXXConstructExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:748`; used at -
- entity: `{"name": "clang::CXXConstructExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "CXXConstructExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   746  #  define CXXCONSTRUCTEXPR(Type, Base) EXPR(Type, Base)
   747  #endif
>  748  CXXCONSTRUCTEXPR(CXXConstructExpr, Expr)
   749  #ifndef CXXTEMPORARYOBJECTEXPR
   750  #  define CXXTEMPORARYOBJECTEXPR(Type, Base) CXXCONSTRUCTEXPR(Type, Base)
```

### 22. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:742`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `bd9d1ebd16155809`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDefaultArgExpr needs `::clang::CXXDefaultArgExpr`; clang::CXXDefaultArgExpr needs `CXXDefaultArgExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:742`; used at -
- entity: `{"name": "clang::CXXDefaultArgExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "CXXDefaultArgExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   740  #  define CXXDEFAULTARGEXPR(Type, Base) EXPR(Type, Base)
   741  #endif
>  742  CXXDEFAULTARGEXPR(CXXDefaultArgExpr, Expr)
   743  #undef CXXDEFAULTARGEXPR
   744  
```

### 23. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:736`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `38f82316685e7409`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDefaultInitExpr needs `::clang::CXXDefaultInitExpr`; clang::CXXDefaultInitExpr needs `CXXDefaultInitExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:736`; used at -
- entity: `{"name": "clang::CXXDefaultInitExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "CXXDefaultInitExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   734  #  define CXXDEFAULTINITEXPR(Type, Base) EXPR(Type, Base)
   735  #endif
>  736  CXXDEFAULTINITEXPR(CXXDefaultInitExpr, Expr)
   737  #undef CXXDEFAULTINITEXPR
   738  
```

### 24. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:730`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `843b9d96dacd3f54`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDeleteExpr needs `::clang::CXXDeleteExpr`; clang::CXXDeleteExpr needs `CXXDeleteExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:730`; used at -
- entity: `{"name": "clang::CXXDeleteExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "CXXDeleteExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   728  #  define CXXDELETEEXPR(Type, Base) EXPR(Type, Base)
   729  #endif
>  730  CXXDELETEEXPR(CXXDeleteExpr, Expr)
   731  #undef CXXDELETEEXPR
   732  
```

### 25. 49 readers, `build/tools/clang/include/clang/AST/StmtNodes.inc:724`

- gap / spelling / place_read_two_ways, state open, blocks not_parsed, id `a3c63ab8ed73d5c8`
- text: one place of a macro is read as entities that need different text, so it keeps its own: clang::CXXDependentScopeMemberExpr needs `::clang::CXXDependentScopeMemberExpr`; clang::CXXDependentScopeMemberExpr needs `CXXDependentScopeMemberExpr`
- place: `build/tools/clang/include/clang/AST/StmtNodes.inc:724`; used at -
- entity: `{"name": "clang::CXXDependentScopeMemberExpr", "kind": "class", "side": "stays", "role": "subject", "owned": true}`
- tried: `{"spelling": "CXXDependentScopeMemberExpr", "refuted_by": ["sema_undeclared_var_use", "sema_unknown_typename"]}`
- first readers: `src/clang/lib/AST/ASTImporter.cpp`, `src/clang/lib/AST/Expr.cpp`, `src/clang/lib/AST/ExprConstant.cpp`

```cpp
   722  #  define CXXDEPENDENTSCOPEMEMBEREXPR(Type, Base) EXPR(Type, Base)
   723  #endif
>  724  CXXDEPENDENTSCOPEMEMBEREXPR(CXXDependentScopeMemberExpr, Expr)
   725  #undef CXXDEPENDENTSCOPEMEMBEREXPR
   726  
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
| StayInUnnamedNamespace | 1, 1 | 0 | `build/tools/clang/include/clang/AST/CommentCommandInfo.inc:11` |
| clang::format and llvm::format | 0, 0 | 0 | - |

## The stayers

movers 0, stayers 14485
- by_rule: {"-:abandoned": 13755, "PhysicalFriend:physical_friend": 85, "S2:member": 3, "S6:pin": 77, "S7:dependent_to_primary": 455, "S7:primary_to_dependent": 110}
- by_class: null

| Entities | Rule | Class | First names |
|---|---|---|---|
| 13755 | -:abandoned | None | `clang::(anonymous enum)`, `clang::(anonymous enum)`, `clang::(anonymous enum)`, `clang::(anonymous enum)` |
| 455 | S7:dependent_to_primary | None | `clang::APValue`, `clang::ASTContext`, `clang::ASTImporter`, `clang::ASTRecordLayout` |
| 110 | S7:primary_to_dependent | None | `clang::ASTDeclReader`, `clang::ASTDeclWriter`, `clang::ASTIdentifierIterator`, `clang::ASTNodeImporter` |
| 85 | PhysicalFriend:physical_friend | None | `clang::hash_value(clang::APValue::LValuePathEntry)`, `clang::operator!=(clang::APValue::LValuePathEntry, clang::APValue::LValuePathEnt`, `clang::operator!=(clang::ASTContext::import_iterator, clang::ASTContext::import_`, `clang::operator!=(clang::BaseUsingDecl::shadow_iterator, clang::BaseUsingDecl::s` |
| 75 | S6:pin | hold:unwritten_opening:stay_not_honoured | `clang::AccessSpecDecl`, `clang::AddrLabelExpr`, `clang::BlockExpr`, `clang::BoundsAttributedType` |
| 3 | S2:member | None | `clang::IncrementalParser`, `clang::ReplCodeCompleter`, `clang::Value` |
| 2 | S6:pin | hold:unwritten_opening:unkeyed_unit | `clang::dataflow::UncheckedOptionalAccessDiagnoser`, `clang::dataflow::UncheckedOptionalAccessModel` |
