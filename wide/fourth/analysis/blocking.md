items 7678, roots 1357, conflicts 2, gaps 7676; readers {"total": 1242, "accepted": 165, "not_parsed": 1054, "refused": 23, "no_verdict": 0}
owned 14494, proposed 14493, declared stays 0

## Why a digest is unknown (`digest_unknown_reasons`, in full)

| Readers | Rows | Reason |
|---|---|---|
| 1054 | 0 | image: UnitHasErrors |
| 1 | 0 | source: the front end refuses the move of the plan: DestinationCollision OneEntity(ClassOrEnum): `clang::SourceMgr` and `llvm::SourceMgr`, at src/clang/include/clang/AST/CommentSema.h:26 and src/llvm/include/llvm/Support/SourceMgr.h:31 |

`digest_table`: `{"accepted": {"equal": 20, "equal_in_core": 0, "different": 0, "unknown": 0}, "undecided": {"equal": 109, "equal_in_core": 0, "different": 0, "unknown": 0}, "refused": {"equal": 58, "equal_in_core": 0, "different": 0, "unknown": 1055}}`

## The 25 roots that block most readers

| Readers | Later errors | Root | Place |
|---|---|---|---|
| 319 | 313 | spelling / parse_expected: `expected identifier` | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:70` |
| 270 | 1379 | spelling / parse_expected_namespace_name: `expected namespace name` | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` |
| 167 | 14 | spelling / sema_member_decl_no_match: `out-of-line declaration of 'createHTMLDiagnosticConsumer' does not match any declaration in namespace 'llvm::ento'` | `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:29` |
| 160 | 307 | spelling / sema_no_member: `no member named 'clang' in the global namespace` | `src/clang/include/clang/AST/RecursiveASTVisitor.h:631` |
| 142 | 1367 | spelling / sema_undeclared_var_use: `use of undeclared identifier 'clang'` | `src/clang/include/clang/Sema/SemaConcept.h:277` |
| 117 | 266 | spelling / sema_no_member: `no member named 'clang' in the global namespace` | `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:234` |
| 78 | 139 | spelling / sema_invalid_operands: `invalid operands to binary expression ('uint64_t' (aka 'unsigned long') and 'CharUnits')` | `src/clang/lib/CodeGen/CGBuilder.h:251` |
| 22 | 0 | proof / Changed: `Changed: llvm::ErrorOr::getStorage()` | `src/llvm/include/llvm/Support/ErrorOr.h:237` |
| 22 | 0 | proof / Changed: `Changed: llvm::ErrorOr::getStorage() const` | `src/llvm/include/llvm/Support/ErrorOr.h:242` |
| 22 | 0 | proof / Changed: `Changed: llvm::ErrorOr::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const` | `src/llvm/include/llvm/Support/ErrorOr.h:233` |
| 22 | 0 | proof / Changed: `Changed: llvm::ErrorOr::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *)` | `src/llvm/include/llvm/Support/ErrorOr.h:230` |
| 22 | 0 | proof / Changed: `Changed: llvm::MapVector::contains(const type-parameter-0-0 &) const` | `src/llvm/include/llvm/ADT/MapVector.h:163` |
| 22 | 0 | proof / Changed: `Changed: llvm::MapVector::erase(const type-parameter-0-0 &)` | `src/llvm/include/llvm/ADT/MapVector.h:214` |
| 22 | 0 | proof / Changed: `Changed: llvm::MapVector::erase(typename type-parameter-0-3::iterator)` | `src/llvm/include/llvm/ADT/MapVector.h:196` |
| 22 | 0 | proof / Changed: `Changed: llvm::MapVector::find(const type-parameter-0-0 &)` | `src/llvm/include/llvm/ADT/MapVector.h:169` |
| 22 | 0 | proof / Changed: `Changed: llvm::MapVector::find(const type-parameter-0-0 &) const` | `src/llvm/include/llvm/ADT/MapVector.h:175` |
| 22 | 0 | proof / Changed: `Changed: llvm::MapVector::lookup(const type-parameter-0-0 &) const` | `src/llvm/include/llvm/ADT/MapVector.h:114` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringMap::contains(llvm::StringRef) const` | `src/llvm/include/llvm/ADT/StringMap.h:273` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringMap::erase(llvm::StringMapIterator<type-parameter-0-0>)` | `src/llvm/include/llvm/ADT/StringMap.h:418` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringMap::erase(llvm::StringRef)` | `src/llvm/include/llvm/ADT/StringMap.h:424` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringMap::lookup(llvm::StringRef) const` | `src/llvm/include/llvm/ADT/StringMap.h:255` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringMap::operator!=(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const` | `src/llvm/include/llvm/ADT/StringMap.h:303` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringMap::operator==(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const` | `src/llvm/include/llvm/ADT/StringMap.h:285` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringMapIterBase::friend llvm::operator==(const type-parameter-0-0 &, const type-parameter-0-0 &)` | `src/llvm/include/llvm/ADT/StringMap.h:454` |
| 22 | 0 | proof / Changed: `Changed: llvm::StringSet::contains(llvm::StringRef) const` | `src/llvm/include/llvm/ADT/StringSet.h:55` |

## One item in full

### 1. 319 readers, `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:70`

- gap / spelling / parse_expected, state open, blocks not_parsed, id `be599172bb6ca066`
- text: expected identifier
- place: `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:70`; used at -
- entity: `{"name": "clang::AnalysisPurgeMode", "kind": "enumeration", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::AnalyzerOptions", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- tried: `{"spelling": "::llvm::PurgeStmt", "refuted_by": ["parse_expected", "sema_no_member"], "readers": {"count": 319, "first": ["src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp", "src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp", "src/clang/lib/ARCMigrate/ARCMT.cpp", "src`
- the tool offers: `{"step": "stay", "line": "stay clang::AnalysisPurgeMode", "command": null}`
- first readers: `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`, `src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp`, `src/clang/lib/ARCMigrate/ARCMT.cpp`

```cpp
    68  
    69  ANALYSIS_PURGE(
>   70      PurgeStmt, "statement",
    71      "Purge symbols, bindings, and constraints before every statement")
    72  
```

### 2. 270 readers, `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126`

- gap / spelling / parse_expected_namespace_name, state open, blocks not_parsed, id `b0401c866c25801d`
- text: expected namespace name
- place: `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126`; used at -
- entity: `{"name": "clang::AnalyzerOptions", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::RecursiveASTVisitor", "kind": "class_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::FoldExpandedConstraint", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/examples/AnnotateFunctions/AnnotateFunctions.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`, `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`

```cpp
   124      parse(Option &O, StringRef ArgName, StringRef ArgValue,
   125            clang::ParsedSourceLocation &Val) {
>  126        using namespace clang;
   127  
   128        Val = ParsedSourceLocation::FromString(ArgValue);
```

### 3. 167 readers, `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:29`

- gap / spelling / sema_member_decl_no_match, state open, blocks not_parsed, id `cf001aba7f448758`
- text: out-of-line declaration of 'createHTMLDiagnosticConsumer' does not match any declaration in namespace 'llvm::ento'
- place: `src/clang/include/clang/StaticAnalyzer/Core/Analyses.def:29`; used at -
- entity: `{"name": "clang::ento::createHTMLDiagnosticConsumer(clang::ento::PathDiagnosticConsumerOptions, std::vector<clang::ento::PathDiagnosticConsumer *> &, const std::basic_string<char> &, const clang::Preprocessor &, const clang::cross_tu::CrossTranslationUnitContext &, const clang::MacroExpansionContext &)", "kind": "function", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "::llvm::ento::createHTMLDiagnosticConsumer", "refuted_by": ["sema_member_decl_no_match", "sema_undeclared_var_use"], "readers": {"count": 168, "first": ["src/clang/lib/Analysis/plugins/CheckerDependencyHandling/CheckerDependencyHandling.cpp", "src/clang/lib/Analysis/plugins/CheckerOpti`
- the tool offers: `{"step": "stay", "line": "stay clang::ento::createHTMLDiagnosticConsumer(clang::ento::PathDiagnosticConsumerOptions, std::vector<clang::ento::PathDiagnosticConsumer *> &, const std::basic_string<char> &, const clang::Preprocessor &, const clang::cross_tu::CrossTranslationUnitContext &, const clang::`
- first readers: `src/clang/lib/Analysis/plugins/CheckerDependencyHandling/CheckerDependencyHandling.cpp`, `src/clang/lib/Analysis/plugins/CheckerOptionHandling/CheckerOptionHandling.cpp`, `src/clang/lib/Analysis/plugins/SampleAnalyzer/MainCallChecker.cpp`

```cpp
    27  
    28  ANALYSIS_DIAGNOSTICS(HTML, "html", "Output analysis results using HTML",
>   29                       createHTMLDiagnosticConsumer)
    30  
    31  ANALYSIS_DIAGNOSTICS(
```

### 4. 160 readers, `src/clang/include/clang/AST/RecursiveASTVisitor.h:631`

- gap / spelling / sema_no_member, state open, blocks not_parsed, id `ffb492a5f85d6159`
- text: no member named 'clang' in the global namespace
- place: `src/clang/include/clang/AST/RecursiveASTVisitor.h:631`; used at `build/tools/clang/include/clang/AST/StmtNodes.inc:24`, `build/tools/clang/include/clang/AST/StmtNodes.inc:34`, `build/tools/clang/include/clang/AST/StmtNodes.inc:44`
- entity: `{"name": "clang::detail::isSameMethod", "kind": "function_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::RecursiveASTVisitor", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "::clang::detail::isSameMethod", "refuted_by": ["sema_no_member"], "readers": {"count": 160, "first": ["src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp", "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp", "src/clang/examples/PrintFunctionNames/PrintFunct`
- the tool offers: `{"step": "stay", "line": "stay clang::detail::isSameMethod", "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::RecursiveASTVisitor", "command": null}`
- first readers: `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`, `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`, `src/clang/examples/PrintFunctionNames/PrintFunctionNames.cpp`

```cpp
   629  #define STMT(CLASS, PARENT)                                                    \
   630    case Stmt::CLASS##Class:                                                     \
>  631      if (::clang::detail::isSameMethod(&RecursiveASTVisitor::Traverse##CLASS,   \
   632                                        &Derived::Traverse##CLASS)) {            \
   633        TRY_TO(WalkUpFrom##CLASS(static_cast<CLANG_NODE_NAME(CLASS) *>(S)));                      \
```

### 5. 142 readers, `src/clang/include/clang/Sema/SemaConcept.h:277`

- gap / spelling / sema_undeclared_var_use, state open, blocks not_parsed, id `04fd0ec892bfb7a4`
- text: use of undeclared identifier 'clang'
- place: `src/clang/include/clang/Sema/SemaConcept.h:277`; used at -
- entity: `{"name": "clang::subsumes", "kind": "function_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::subsumes", "kind": "function_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::FoldExpandedConstraint", "kind": "class", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "clang::subsumes", "refuted_by": ["sema_undeclared_var_use"], "readers": {"count": 142, "first": ["src/clang/examples/Attribute/Attribute.cpp", "src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp", "src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp", "src/cla`
- the tool offers: `{"step": "stay", "line": "stay clang::subsumes", "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::subsumes", "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::FoldExpandedConstraint", "command": null}`
- first readers: `src/clang/examples/Attribute/Attribute.cpp`, `src/clang/examples/CallSuperAttribute/CallSuperAttrInfo.cpp`, `src/clang/examples/LLVMPrintFunctionNames/LLVMPrintFunctionNames.cpp`

```cpp
   275    NormalForm PDNF = makeDNF(this->Constraint);
   276    NormalForm QCNF = makeCNF(Other.Constraint);
>  277    return clang::subsumes(PDNF, QCNF, E);
   278  }
   279  
```

### 6. 117 readers, `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:234`

- gap / spelling / sema_no_member, state open, blocks not_parsed, id `fd8425a946b8a864`
- text: no member named 'clang' in the global namespace
- place: `src/clang/include/clang/ASTMatchers/ASTMatchersMacros.h:234`; used at `src/clang/include/clang/ASTMatchers/ASTMatchers.h:247`, `src/clang/include/clang/ASTMatchers/ASTMatchers.h:268`, `src/clang/include/clang/ASTMatchers/ASTMatchers.h:631`
- entity: `{"name": "clang::ast_matchers::internal::matcher_isStaticStorageClassMatcher", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::internal::MatcherInterface", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::internal::matcher_isPublicMatcher", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::internal::matcher_isExpansionInMainFileMatcher", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::internal::matcher_isInlineMatcher", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- entity: `{"name": "clang::ast_matchers::internal::matcher_isPrivateMatcher", "kind": "class_template", "side": "moves", "role": "subject", "owned": true}`
- tried: `{"spelling": "::clang::ast_matchers::internal::MatcherInterface", "refuted_by": ["sema_no_member"], "readers": {"count": 117, "first": ["src/clang/lib/ASTMatchers/ASTMatchFinder.cpp", "src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp", "src/clang/lib/ASTMatchers/Dynamic/Diagnostics.cpp", "src/clang`
- the tool offers: `{"step": "stay", "line": "stay clang::ast_matchers::internal::matcher_isStaticStorageClassMatcher", "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::ast_matchers::internal::MatcherInterface", "command": null}`
- the tool offers: `{"step": "stay", "line": "stay clang::ast_matchers::internal::matcher_isPublicMatcher", "command": null}`
- first readers: `src/clang/lib/ASTMatchers/ASTMatchFinder.cpp`, `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp`, `src/clang/lib/ASTMatchers/Dynamic/Diagnostics.cpp`

```cpp
   232    template <typename NodeType>                                                 \
   233    class matcher_##DefineMatcher##Matcher                                       \
>  234        : public ::clang::ast_matchers::internal::MatcherInterface<NodeType> {   \
   235    public:                                                                      \
   236      bool matches(const NodeType &Node,                                         \
```

### 7. 78 readers, `src/clang/lib/CodeGen/CGBuilder.h:251`

- gap / spelling / sema_invalid_operands, state open, blocks not_parsed, id `61ba47ad0d2c6576`
- text: invalid operands to binary expression ('uint64_t' (aka 'unsigned long') and 'CharUnits')
- place: `src/clang/lib/CodeGen/CGBuilder.h:251`; used at -
- entity: `{"name": "clang::CodeGen::CGBuilderTy", "kind": "class", "side": "moves", "role": "enclosing", "owned": true}`
- the tool offers: `{"step": "stay", "line": "stay clang::CodeGen::CGBuilderTy", "command": null}`
- first readers: `src/clang/lib/CodeGen/ABIInfo.cpp`, `src/clang/lib/CodeGen/ABIInfoImpl.cpp`, `src/clang/lib/CodeGen/CGAtomic.cpp`

```cpp
   249                            {getSize(CharUnits::Zero()), getSize(Index)}, Name),
   250          ElTy->getElementType(),
>  251          Addr.getAlignment().alignmentAtOffset(Index * EltSize),
   252          Addr.isKnownNonNull());
   253    }
```

### 8. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:237`

- gap / proof / Changed, state open, blocks refused, id `500f03730591c502`
- text: Changed: llvm::ErrorOr::getStorage()
- place: `src/llvm/include/llvm/Support/ErrorOr.h:237`; used at -
- entity: `{"name": "llvm::ErrorOr::getStorage()", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   235    storage_type *getStorage() {
   236      assert(!HasError && "Cannot get value when an error exists!");
>  237      return reinterpret_cast<storage_type *>(&TStorage);
   238    }
   239  
```

### 9. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:242`

- gap / proof / Changed, state open, blocks refused, id `ea5451825e743cde`
- text: Changed: llvm::ErrorOr::getStorage() const
- place: `src/llvm/include/llvm/Support/ErrorOr.h:242`; used at -
- entity: `{"name": "llvm::ErrorOr::getStorage() const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   240    const storage_type *getStorage() const {
   241      assert(!HasError && "Cannot get value when an error exists!");
>  242      return reinterpret_cast<const storage_type *>(&TStorage);
   243    }
   244  
```

### 10. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:233`

- gap / proof / Changed, state open, blocks refused, id `0dfcb9030b564b6f`
- text: Changed: llvm::ErrorOr::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const
- place: `src/llvm/include/llvm/Support/ErrorOr.h:233`; used at -
- entity: `{"name": "llvm::ErrorOr::toPointer(const std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   231    }
   232  
>  233    const_pointer toPointer(const wrap *Val) const { return &Val->get(); }
   234  
   235    storage_type *getStorage() {
```

### 11. 22 readers, `src/llvm/include/llvm/Support/ErrorOr.h:230`

- gap / proof / Changed, state open, blocks refused, id `675520d7be29949d`
- text: Changed: llvm::ErrorOr::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *)
- place: `src/llvm/include/llvm/Support/ErrorOr.h:230`; used at -
- entity: `{"name": "llvm::ErrorOr::toPointer(std::reference_wrapper<typename remove_reference<type-parameter-0-0>::type> *)", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   228  
   229    pointer toPointer(wrap *Val) {
>  230      return &Val->get();
   231    }
   232  
```

### 12. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:163`

- gap / proof / Changed, state open, blocks refused, id `42e5560bf7e99d2d`
- text: Changed: llvm::MapVector::contains(const type-parameter-0-0 &) const
- place: `src/llvm/include/llvm/ADT/MapVector.h:163`; used at -
- entity: `{"name": "llvm::MapVector::contains(const type-parameter-0-0 &) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   161    }
   162  
>  163    bool contains(const KeyT &Key) const { return Map.find(Key) != Map.end(); }
   164  
   165    size_type count(const KeyT &Key) const { return contains(Key) ? 1 : 0; }
```

### 13. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:214`

- gap / proof / Changed, state open, blocks refused, id `219cfaadf4030577`
- text: Changed: llvm::MapVector::erase(const type-parameter-0-0 &)
- place: `src/llvm/include/llvm/ADT/MapVector.h:214`; used at -
- entity: `{"name": "llvm::MapVector::erase(const type-parameter-0-0 &)", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   212    size_type erase(const KeyT &Key) {
   213      auto Iterator = find(Key);
>  214      if (Iterator == end())
   215        return 0;
   216      erase(Iterator);
```

### 14. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:196`

- gap / proof / Changed, state open, blocks refused, id `8bb33ffa75553f04`
- text: Changed: llvm::MapVector::erase(typename type-parameter-0-3::iterator)
- place: `src/llvm/include/llvm/ADT/MapVector.h:196`; used at -
- entity: `{"name": "llvm::MapVector::erase(typename type-parameter-0-3::iterator)", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   194      Map.erase(Iterator->first);
   195      auto Next = Vector.erase(Iterator);
>  196      if (Next == Vector.end())
   197        return Next;
   198  
```

### 15. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:169`

- gap / proof / Changed, state open, blocks refused, id `400ca69dd299d461`
- text: Changed: llvm::MapVector::find(const type-parameter-0-0 &)
- place: `src/llvm/include/llvm/ADT/MapVector.h:169`; used at -
- entity: `{"name": "llvm::MapVector::find(const type-parameter-0-0 &)", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   167    iterator find(const KeyT &Key) {
   168      typename MapType::const_iterator Pos = Map.find(Key);
>  169      return Pos == Map.end()? Vector.end() :
   170                              (Vector.begin() + Pos->second);
   171    }
```

### 16. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:175`

- gap / proof / Changed, state open, blocks refused, id `4cf13c44951cc293`
- text: Changed: llvm::MapVector::find(const type-parameter-0-0 &) const
- place: `src/llvm/include/llvm/ADT/MapVector.h:175`; used at -
- entity: `{"name": "llvm::MapVector::find(const type-parameter-0-0 &) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   173    const_iterator find(const KeyT &Key) const {
   174      typename MapType::const_iterator Pos = Map.find(Key);
>  175      return Pos == Map.end()? Vector.end() :
   176                              (Vector.begin() + Pos->second);
   177    }
```

### 17. 22 readers, `src/llvm/include/llvm/ADT/MapVector.h:114`

- gap / proof / Changed, state open, blocks refused, id `b19c6b33f122c7d6`
- text: Changed: llvm::MapVector::lookup(const type-parameter-0-0 &) const
- place: `src/llvm/include/llvm/ADT/MapVector.h:114`; used at -
- entity: `{"name": "llvm::MapVector::lookup(const type-parameter-0-0 &) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   112                    "Cannot call lookup() if ValueT is not copyable.");
   113      typename MapType::const_iterator Pos = Map.find(Key);
>  114      return Pos == Map.end()? ValueT() : Vector[Pos->second].second;
   115    }
   116  
```

### 18. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:273`

- gap / proof / Changed, state open, blocks refused, id `b2f84884b8671c75`
- text: Changed: llvm::StringMap::contains(llvm::StringRef) const
- place: `src/llvm/include/llvm/ADT/StringMap.h:273`; used at -
- entity: `{"name": "llvm::StringMap::contains(llvm::StringRef) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   271  
   272    /// contains - Return true if the element is in the map, false otherwise.
>  273    bool contains(StringRef Key) const { return find(Key) != end(); }
   274  
   275    /// count - Return 1 if the element is in the map, 0 otherwise.
```

### 19. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:418`

- gap / proof / Changed, state open, blocks refused, id `5f59c64c0cbd21da`
- text: Changed: llvm::StringMap::erase(llvm::StringMapIterator<type-parameter-0-0>)
- place: `src/llvm/include/llvm/ADT/StringMap.h:418`; used at -
- entity: `{"name": "llvm::StringMap::erase(llvm::StringMapIterator<type-parameter-0-0>)", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   416    void erase(iterator I) {
   417      MapEntryTy &V = *I;
>  418      remove(&V);
   419      V.Destroy(getAllocator());
   420    }
```

### 20. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:424`

- gap / proof / Changed, state open, blocks refused, id `cf0024bbde18fc6d`
- text: Changed: llvm::StringMap::erase(llvm::StringRef)
- place: `src/llvm/include/llvm/ADT/StringMap.h:424`; used at -
- entity: `{"name": "llvm::StringMap::erase(llvm::StringRef)", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   422    bool erase(StringRef Key) {
   423      iterator I = find(Key);
>  424      if (I == end())
   425        return false;
   426      erase(I);
```

### 21. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:255`

- gap / proof / Changed, state open, blocks refused, id `069ce6c27a53ae72`
- text: Changed: llvm::StringMap::lookup(llvm::StringRef) const
- place: `src/llvm/include/llvm/ADT/StringMap.h:255`; used at -
- entity: `{"name": "llvm::StringMap::lookup(llvm::StringRef) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   253    ValueTy lookup(StringRef Key) const {
   254      const_iterator Iter = find(Key);
>  255      if (Iter != end())
   256        return Iter->second;
   257      return ValueTy();
```

### 22. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:303`

- gap / proof / Changed, state open, blocks refused, id `c8155cf9c8134490`
- text: Changed: llvm::StringMap::operator!=(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const
- place: `src/llvm/include/llvm/ADT/StringMap.h:303`; used at -
- entity: `{"name": "llvm::StringMap::operator!=(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   301    }
   302  
>  303    bool operator!=(const StringMap &RHS) const { return !(*this == RHS); }
   304  
   305    /// insert - Insert the specified key/value pair into the map.  If the key
```

### 23. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:285`

- gap / proof / Changed, state open, blocks refused, id `7d3023749cb061b7`
- text: Changed: llvm::StringMap::operator==(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const
- place: `src/llvm/include/llvm/ADT/StringMap.h:285`; used at -
- entity: `{"name": "llvm::StringMap::operator==(const llvm::StringMap<type-parameter-0-0, type-parameter-0-1> &) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   283    /// equal - check whether both of the containers are equal.
   284    bool operator==(const StringMap &RHS) const {
>  285      if (size() != RHS.size())
   286        return false;
   287  
```

### 24. 22 readers, `src/llvm/include/llvm/ADT/StringMap.h:454`

- gap / proof / Changed, state open, blocks refused, id `1fcf7369c884be94`
- text: Changed: llvm::StringMapIterBase::friend llvm::operator==(const type-parameter-0-0 &, const type-parameter-0-0 &)
- place: `src/llvm/include/llvm/ADT/StringMap.h:454`; used at -
- entity: `{"name": "llvm::StringMapIterBase::friend llvm::operator==(const type-parameter-0-0 &, const type-parameter-0-0 &)", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
   452  
   453    friend bool operator==(const DerivedTy &LHS, const DerivedTy &RHS) {
>  454      return LHS.Ptr == RHS.Ptr;
   455    }
   456  
```

### 25. 22 readers, `src/llvm/include/llvm/ADT/StringSet.h:55`

- gap / proof / Changed, state open, blocks refused, id `d29650d26e125400`
- text: Changed: llvm::StringSet::contains(llvm::StringRef) const
- place: `src/llvm/include/llvm/ADT/StringSet.h:55`; used at -
- entity: `{"name": "llvm::StringSet::contains(llvm::StringRef) const", "kind": null, "side": "read_only", "role": "enclosing", "owned": null}`
- entity: `{"name": "clang::extractapi::DeclarationFragmentsBuilder", "kind": "class", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::partitionIntoIntervalsImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::buildInterval", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::ento::removeDeadImpl", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- entity: `{"name": "clang::internal::fillIntervalNode", "kind": "function_template", "side": "moves", "role": "near", "owned": true}`
- first readers: `src/clang/lib/AST/Comment.cpp`, `src/clang/lib/AST/Interp/EvaluationResult.cpp`, `src/clang/lib/AST/Interp/MemberPointer.cpp`

```cpp
    53  
    54    /// Check if the set contains the given \c key.
>   55    bool contains(StringRef key) const { return Base::FindKey(key) != -1; }
    56  };
    57  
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

movers 0, stayers 14494
- by_rule: {"-:abandoned": 14493, "S6:pin": 1}
- by_class: null

| Entities | Rule | Class | First names |
|---|---|---|---|
| 14493 | -:abandoned | None | `clang::(anonymous enum)`, `clang::(anonymous enum)`, `clang::(anonymous enum)`, `clang::(anonymous enum)` |
| 1 | S6:pin | hold:unwritten_opening:stay_not_honoured | `clang::dataflow::test::SolverTest` |
