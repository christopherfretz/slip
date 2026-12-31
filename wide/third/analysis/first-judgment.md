readers with a file name found: 1171 of 1173

## The first errors of the 1109 images that do not parse

images with a recorded first error 1109, different texts 5

| Images | First error | Its most frequent place | Images there | One reader |
|---|---|---|---|---|
| 576 | forward declaration of class cannot have a nested name specifier | `build/tools/clang/include/clang/AST/StmtNodes.inc:388` | 576 | `c95df772e634` |
| 248 | expected namespace name | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` | 48 | `src/clang/lib/ARCMigrate/ARCMT.cpp` |
| 172 | redefinition of 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:1775` | 172 | `src/clang/lib/AST/ASTImporter.cpp` |
| 65 | use of undeclared identifier 'clang' | `src/clang/lib/Driver/ToolChains/Arch/ARM.cpp:18` | 1 | `src/clang/lib/Driver/ToolChains/Arch/ARM.cpp` |
| 48 | redefinition of 'Type' | `src/llvm/include/llvm/IR/Type.h:45` | 35 | `src/clang/lib/CodeGen/CGAtomic.cpp` |

first errors by file of their place:

| Images | File |
|---|---|
| 576 | `build/tools/clang/include/clang/AST/StmtNodes.inc` |
| 172 | `src/clang/include/clang/AST/Expr.h` |
| 48 | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h` |
| 35 | `src/llvm/include/llvm/IR/Type.h` |
| 13 | `src/clang/include/clang/AST/Type.h` |
| 2 | `src/clang/lib/AST/ExprConstShared.h` |
| 1 | `src/clang/unittests/Basic/FileManagerTest.cpp` |
| 1 | `src/clang/lib/Basic/Targets.cpp` |
| 1 | `src/clang/lib/APINotes/APINotesManager.cpp` |
| 1 | `src/clang/lib/Basic/SourceMgrAdapter.cpp` |
| 1 | `src/clang/lib/Frontend/ChainedDiagnosticConsumer.cpp` |
| 1 | `src/clang/unittests/Driver/SanitizerArgsTest.cpp` |
| 1 | `src/clang/lib/StaticAnalyzer/Core/APSIntType.cpp` |
| 1 | `src/clang/tools/diagtool/DiagnosticNames.cpp` |
| 1 | `src/clang/lib/Lex/PPMacroExpansion.cpp` |

## The 25 errors that most images have (not roots: one error can follow from another)

different texts: 8896

| Images | Errors | Error | Most frequent place | The line there before the edits |
|---|---|---|---|---|
| 977 | 1593 | expected namespace name | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` | `using namespace clang;` |
| 827 | 8847 | forward declaration of class cannot have a nested name specifier | `build/tools/clang/include/clang/AST/StmtNodes.inc:388` | `ABSTRACT_STMT(FULLEXPR(FullExpr, Expr))` |
| 802 | 802 | no class named 'CXXNamedCastExpr' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:560` | `CXXCONSTCASTEXPR(CXXConstCastExpr, CXXNamedCastExpr)` |
| 802 | 802 | no class named 'OMPExecutableDirective' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:1040` | `#  define OMPTARGETTEAMSDIRECTIVE(Type, Base) OMPEXECUTABLEDIRECTIVE(Type, Base)` |
| 802 | 802 | no class named 'OMPLoopBasedDirective' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:1200` | `#  define OMPTEAMSGENERICLOOPDIRECTIVE(Type, Base) OMPLOOPDIRECTIVE(Type, Base)` |
| 802 | 802 | no class named 'OMPLoopDirective' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:1236` | `#  define OMPTASKLOOPDIRECTIVE(Type, Base) OMPLOOPDIRECTIVE(Type, Base)` |
| 802 | 802 | no class named 'OMPLoopTransformationDirective' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:1206` | `#  define OMPTEAMSDISTRIBUTESIMDDIRECTIVE(Type, Base) OMPLOOPDIRECTIVE(Type, Base)` |
| 802 | 802 | no class named 'OpenACCAssociatedStmtConstruct' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:972` | `OBJCATTRYSTMT(ObjCAtTryStmt, Stmt)` |
| 802 | 802 | no class named 'OpenACCConstructStmt' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:964` | `#  define OBJCAUTORELEASEPOOLSTMT(Type, Base) STMT(Type, Base)` |
| 799 | 799 | redefinition of 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:1775` | `class StringLiteral final` |
| 791 | 791 | incompatible pointer types assigning to 'llvm::Stmt *' from 'StringLiteral *' | `src/clang/include/clang/AST/Expr.h:2010` | `*getTrailingObjects<Stmt *>() = SL;` |
| 791 | 794 | no member named 'getByteLength' in 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:4829` | `size_t getDataElementCount() const { return BinaryData->getByteLength(); }` |
| 791 | 796 | no member named 'getBytes' in 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:4909` | `StringRef DataRef = EExpr->Data->BinaryData->getBytes();` |
| 791 | 791 | static_cast from 'llvm::Stmt *' to 'StringLiteral *' is not allowed | `src/clang/include/clang/AST/Expr.h:2037` | `? static_cast<StringLiteral *>(*getTrailingObjects<Stmt *>())` |
| 791 | 791 | static_cast from 'llvm::Stmt *const' to 'StringLiteral *' is not allowed | `src/clang/include/clang/AST/Expr.h:2043` | `? static_cast<StringLiteral *>(*getTrailingObjects<Stmt *>())` |
| 666 | 666 | cannot initialize a member subobject of type 'Stmt *' with an lvalue of type 'StringLiteral *' | `src/clang/include/clang/AST/ExprObjC.h:57` | `: Expr(ObjCStringLiteralClass, T, VK_PRValue, OK_Ordinary), String(SL),` |
| 666 | 666 | incompatible pointer types assigning to 'Stmt *' from 'StringLiteral *' | `src/clang/include/clang/AST/ExprObjC.h:66` | `void setString(StringLiteral *S) { String = S; }` |
| 637 | 637 | no class named 'AbstractConditionalOperator' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:882` | `ABSTRACT_STMT(SWITCHCASE(SwitchCase, Stmt))` |
| 636 | 636 | no class named 'CoroutineSuspendExpr' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:491` | `#ifndef CONCEPTSPECIALIZATIONEXPR` |
| 636 | 636 | no class named 'ExplicitCastExpr' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:548` | `CXXREINTERPRETCASTEXPR(CXXReinterpretCastExpr, CXXNamedCastExpr)` |
| 636 | 636 | no class named 'FullExpr' in namespace 'llvm' | `build/tools/clang/include/clang/AST/StmtNodes.inc:408` | `FLOATINGLITERAL(FloatingLiteral, Expr)` |
| 349 | 458 | use of undeclared identifier 'clang' | `src/clang/include/clang/Sema/SemaConcept.h:277` | `return clang::subsumes(PDNF, QCNF, E);` |
| 313 | 313 | redefinition of 'ArrayType' | `src/llvm/include/llvm/IR/DerivedTypes.h:371` | `class ArrayType : public Type {` |
| 313 | 313 | redefinition of 'FunctionType' | `src/llvm/include/llvm/IR/DerivedTypes.h:103` | `class FunctionType : public Type {` |
| 313 | 313 | redefinition of 'PointerType' | `src/llvm/include/llvm/IR/DerivedTypes.h:646` | `class PointerType : public Type {` |

## The renamed names in the errors

- `CallingConv`: 0 errors in 0 images, first error of 0
- `SyncScope`: 0 errors in 0 images, first error of 0
- `format`: 0 errors in 0 images, first error of 0
- `TargetOptions`: 0 errors in 0 images, first error of 0
- `isASCII`: 0 errors in 0 images, first error of 0
- `Module`: 0 errors in 0 images, first error of 0
- `isDigit`: 0 errors in 0 images, first error of 0
- `isHexDigit`: 0 errors in 0 images, first error of 0

errors of the two kinds that were conflicts (`redefinition of ...`), by text:

| Images | First error of | Text | Places |
|---|---|---|---|
| 799 | 172 | redefinition of 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:1775` |
| 313 | 0 | redefinition of 'ArrayType' | `src/llvm/include/llvm/IR/DerivedTypes.h:371`, `src/clang/include/clang/AST/Type.h:3539` |
| 313 | 0 | redefinition of 'FunctionType' | `src/llvm/include/llvm/IR/DerivedTypes.h:103`, `src/clang/include/clang/AST/Type.h:4277` |
| 313 | 0 | redefinition of 'PointerType' | `src/llvm/include/llvm/IR/DerivedTypes.h:646`, `src/clang/include/clang/AST/Type.h:3160` |
| 313 | 48 | redefinition of 'Type' | `src/llvm/include/llvm/IR/Type.h:45`, `src/clang/include/clang/AST/Type.h:1829` |
| 313 | 0 | redefinition of 'VectorType' | `src/llvm/include/llvm/IR/DerivedTypes.h:403`, `src/clang/include/clang/AST/Type.h:3990` |
| 99 | 0 | redefinition of 'BinaryOperator' | `src/clang/include/clang/AST/Expr.h:3860`, `src/llvm/include/llvm/IR/InstrTypes.h:188` |
| 99 | 0 | redefinition of 'UnaryOperator' | `src/clang/include/clang/AST/Expr.h:2186`, `src/llvm/include/llvm/IR/InstrTypes.h:106` |
| 95 | 0 | redefinition of 'ConstantExpr' | `src/clang/include/clang/AST/Expr.h:1075`, `src/llvm/include/llvm/IR/Constants.h:1084` |
| 8 | 0 | redefinition of 'Value' | `src/clang/include/clang/Interpreter/Value.h:93`, `src/llvm/include/llvm/IR/Value.h:74` |
| 1 | 0 | redefinition of 'implements_children' as different kind of symbol | `src/clang/lib/AST/Stmt.cpp:259` |
| 1 | 0 | redefinition of 'implements_getBeginLoc' as different kind of symbol | `src/clang/lib/AST/Stmt.cpp:266` |
| 1 | 0 | redefinition of 'implements_getEndLoc' as different kind of symbol | `src/clang/lib/AST/Stmt.cpp:270` |
| 1 | 0 | redefinition of 'hasElementType' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<QualType, llvm::ast_matchers::internal::TypeMatcherhasElementTypeGetter, l | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1081` |
| 1 | 0 | redefinition of 'hasElementTypeLoc' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<TypeLoc, llvm::ast_matchers::internal::TypeLocMatcherhasElementTypeGett | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1080` |
| 1 | 0 | redefinition of 'hasValueType' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<QualType, llvm::ast_matchers::internal::TypeMatcherhasValueTypeGetter, llvm: | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1084` |
| 1 | 0 | redefinition of 'hasValueTypeLoc' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<TypeLoc, llvm::ast_matchers::internal::TypeLocMatcherhasValueTypeGetter,  | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1083` |
| 1 | 0 | redefinition of 'pointee' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<QualType, llvm::ast_matchers::internal::TypeMatcherpointeeGetter, llvm::ast_match | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1086` |
| 1 | 0 | redefinition of 'pointeeLoc' with a different type: 'const ::llvm::ast_matchers::internal::TypeTraversePolymorphicMatcher<TypeLoc, llvm::ast_matchers::internal::TypeLocMatcherpointeeGetter, llvm::ast_ | `src/clang/lib/ASTMatchers/ASTMatchersInternal.cpp:1085` |

## Readers refused although their image parses

distinct readers: 64

| Readers | Findings | Reason: kind | Most frequent place, node | One reader |
|---|---|---|---|---|
| 64 | 208 | finding: Removed | `src/clang/include/clang/Tooling/Inclusions/IncludeStyle.h:174` static_assert  (56) | `src/clang/lib/AST/CommentParser.cpp` |
| 64 | 255 | finding: Added | `:0`   (255) | `src/clang/lib/AST/CommentParser.cpp` |
| 63 | 5706 | finding: Changed | `src/llvm/include/llvm/Support/ErrorOr.h:184` DeclRefExpr  (63) | `src/clang/lib/AST/CommentParser.cpp` |
| 43 | 174 | finding: DerivedIndeterminate | `src/llvm/include/llvm/Support/HashBuilder.h:208` substitution unaccounted substitution/unaccounted (83) | `src/clang/lib/Format/BreakableToken.cpp` |
| 2 | 6 | finding: DerivedChanged | `src/llvm/include/llvm/Support/FormatVariadicDetails.h:83` declarations  (3) | `src/clang/lib/Tooling/Inclusions/HeaderIncludes.cpp` |

refutations without a reader: {'binding': 13, 'ownership_merge': 5}
- binding:  `src/clang/include/clang/AST/Decl.h:1960` `StringLiteral *> {`
- binding:  `src/clang/include/clang/AST/Decl.h:1972` `StringLiteral *DeletedMessage = nullptr);`
- binding:  `src/clang/include/clang/AST/Decl.h:1980` `StringLiteral *getDeletedMessage() const {`
- binding:  `src/clang/include/clang/AST/Decl.h:1981` `return HasDeletedMessage ? *getTrailingObjects<StringLiteral *>()`
- binding:  `src/clang/include/clang/AST/Decl.h:1985` `void setDeletedMessage(StringLiteral *Message);`
- binding:  `src/clang/include/clang/AST/Decl.h:2473` `void setDeletedAsWritten(bool D = true, StringLiteral *Message = nullptr);`
- binding:  `src/clang/include/clang/AST/Decl.h:2630` `StringLiteral *getDeletedMessage() const {`
- binding:  `src/clang/include/clang/AST/Decl.h:4394` `StringLiteral *AsmString;`
- binding:  `src/clang/include/clang/AST/Decl.h:4397` `FileScopeAsmDecl(DeclContext *DC, StringLiteral *asmstring,`
- binding:  `src/clang/include/clang/AST/Decl.h:4405` `StringLiteral *Str, SourceLocation AsmLoc,`
- binding:  `src/clang/include/clang/AST/Decl.h:4417` `const StringLiteral *getAsmString() const { return AsmString; }`
- binding:  `src/clang/include/clang/AST/Decl.h:4418` `StringLiteral *getAsmString() { return AsmString; }`
- binding:  `src/clang/include/clang/AST/Decl.h:4419` `void setAsmString(StringLiteral *Asm) { AsmString = Asm; }`
- ownership_merge: llvm::FunctionType 
- ownership_merge: llvm::ArrayType 
- ownership_merge: llvm::PointerType 
- ownership_merge: llvm::Type 
- ownership_merge: llvm::VectorType 

## Openings not written

- after plan 1: `src/clang/lib/Analysis/FlowSensitive/Models/UncheckedOptionalAccessModel.cpp:38`, `unkeyed_unit`: `clang::dataflow::UncheckedOptionalAccessModel`
- after plan 1: `src/clang/unittests/Analysis/FlowSensitive/SolverTest.h:17`, `stay_not_honoured`: `clang::dataflow::test::SolverTest`
- after plan 1: `src/clang/lib/Analysis/FlowSensitive/Models/UncheckedOptionalAccessModel.cpp:38`, `unkeyed_unit`: `clang::dataflow::UncheckedOptionalAccessDiagnoser`

sites by class: `{"comment_in_name": 2, "contested": 593, "crossing": 5710, "declarator_placement_unknown": 13278, "found_split": 189, "include_split": 83, "macro_body": 35, "pasted": 302, "proposed": 128548, "shadow_declined": 223, "spell_rejected": 53010, "stay_not_honoured": 1, "stringized": 22673, "unedited": 560300, "unkeyed_unit": 3, "unnamed_view": 23, "uses_disagree": 84}`

## The next judgment, as far as the log has it

judgment 2: finished 1160 of 1242. The same readers in judgment 1 and in this one: {'diagnosed -> diagnosed': 847, 'ok -> ok': 112, 'diagnosed -> ok': 201}; not finished, by their state in judgment 1: {'ok': 21, 'diagnosed': 61}

| Images that parse now | Their first error in judgment 1 |
|---|---|
| 148 | expected namespace name |
| 53 | use of undeclared identifier 'clang' |

| Images that still do not parse | Their first error in judgment 1 |
|---|---|
| 548 | forward declaration of class cannot have a nested name specifier |
| 167 | redefinition of 'StringLiteral' |
| 76 | expected namespace name |
| 47 | redefinition of 'Type' |
| 7 | use of undeclared identifier 'clang' |
| 2 | (file not matched) |
