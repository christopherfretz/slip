stay-explain files: 2

## `stay-explain.1`: 2722 entities stay, 0 movers given up at the end, other lines {'adl_reach_lost': 398}

| Entities | Rule | Arm |
|---|---|---|
| 951 | S7 | unit_text |
| 720 | S1 | dependency |
| 445 | S2 | member |
| 280 | S7 | dependent_to_primary |
| 122 | S2 | declared_only |
| 114 | S7 | primary_to_dependent |
| 90 | PhysicalFriend | physical_friend |

stay by a rule of their own: 1287; followers: 1435

| Followers | Root | Rule | Place |
|---|---|---|---|
| 914 | `clang::ASTNodeKind` | S2:member | decl=src/clang/include/clang/AST/ASTTypeTraits.h |
| 74 | `clang::OMPExecutableDirective` | S2:member | decl=src/clang/include/clang/AST/StmtOpenMP.h |
| 65 | `clang::OMPIfClause` | S2:member | decl=src/clang/include/clang/AST/OpenMPClause.h |
| 51 | `clang::ObjCMessageExpr` | S2:member | decl=src/clang/include/clang/AST/ExprObjC.h |
| 43 | `clang::ASTContext` | S2:member | decl=src/clang/include/clang/AST/ASTContext.h |
| 41 | `clang::Stmt` | S2:member | decl=src/clang/include/clang/AST/Stmt.h |
| 35 | `clang::DeclContext` | S2:member | decl=src/clang/include/clang/AST/DeclBase.h |
| 30 | `clang::Type_clang` | S2:member | decl=src/clang/include/clang/AST/Type.h |
| 17 | `clang::DynTypedNode` | S2:member | decl=src/clang/include/clang/AST/ASTTypeTraits.h |
| 16 | `clang::CFGElement` | S2:member | decl=src/clang/include/clang/Analysis/CFG.h |
| 13 | `clang::Decl` | S2:member | decl=src/clang/include/clang/AST/DeclBase.h |
| 11 | `clang::ObjCInterfaceDecl` | S2:member | decl=src/clang/include/clang/AST/DeclObjC.h |
| 9 | `clang::CastExpr` | S2:member | decl=src/clang/include/clang/AST/Expr.h |
| 7 | `clang::TypeLoc` | S2:member | decl=src/clang/include/clang/AST/TypeLoc.h |
| 6 | `clang::FriendDecl` | S2:member | decl=src/clang/include/clang/AST/DeclFriend.h |

named classes: clang::IncrementalParser stays (S7:primary_to_dependent); clang::Value moves or is not listed; clang::ReplCodeCompleter moves or is not listed; clang::ASTContext stays (S2:member); clang::SourceLocation stays (S2:member); clang::Type moves or is not listed; clang::Expr stays (S2:member); clang::Stmt stays (S2:member); clang::Decl stays (S2:member); clang::Redeclarable stays (S7:primary_to_dependent)
pins by place: none

## `stay-explain.2`: 2781 entities stay, 4029 movers given up at the end

| Entities | Rule | Arm |
|---|---|---|
| 951 | S7 | unit_text |
| 720 | S1 | dependency |
| 445 | S2 | member |
| 280 | S7 | dependent_to_primary |
| 122 | S2 | declared_only |
| 114 | S7 | primary_to_dependent |
| 90 | PhysicalFriend | physical_friend |
| 59 | S6 | pin |

stay by a rule of their own: 1346; followers: 1435

| Followers | Root | Rule | Place |
|---|---|---|---|
| 914 | `clang::ASTNodeKind` | S2:member | decl=src/clang/include/clang/AST/ASTTypeTraits.h |
| 74 | `clang::OMPExecutableDirective` | S2:member | decl=src/clang/include/clang/AST/StmtOpenMP.h |
| 65 | `clang::OMPIfClause` | S2:member | decl=src/clang/include/clang/AST/OpenMPClause.h |
| 51 | `clang::ObjCMessageExpr` | S2:member | decl=src/clang/include/clang/AST/ExprObjC.h |
| 43 | `clang::ASTContext` | S2:member | decl=src/clang/include/clang/AST/ASTContext.h |
| 41 | `clang::Stmt` | S2:member | decl=src/clang/include/clang/AST/Stmt.h |
| 35 | `clang::DeclContext` | S2:member | decl=src/clang/include/clang/AST/DeclBase.h |
| 30 | `clang::Type_clang` | S2:member | decl=src/clang/include/clang/AST/Type.h |
| 17 | `clang::DynTypedNode` | S2:member | decl=src/clang/include/clang/AST/ASTTypeTraits.h |
| 16 | `clang::CFGElement` | S2:member | decl=src/clang/include/clang/Analysis/CFG.h |
| 13 | `clang::Decl` | S2:member | decl=src/clang/include/clang/AST/DeclBase.h |
| 11 | `clang::ObjCInterfaceDecl` | S2:member | decl=src/clang/include/clang/AST/DeclObjC.h |
| 9 | `clang::CastExpr` | S2:member | decl=src/clang/include/clang/AST/Expr.h |
| 7 | `clang::TypeLoc` | S2:member | decl=src/clang/include/clang/AST/TypeLoc.h |
| 6 | `clang::FriendDecl` | S2:member | decl=src/clang/include/clang/AST/DeclFriend.h |

named classes: clang::IncrementalParser stays (S7:primary_to_dependent); clang::Value moves or is not listed; clang::ReplCodeCompleter moves or is not listed; clang::ASTContext stays (S2:member); clang::SourceLocation stays (S2:member); clang::Type moves or is not listed; clang::Expr stays (S2:member); clang::Stmt stays (S2:member); clang::Decl stays (S2:member); clang::Redeclarable stays (S7:primary_to_dependent)
pins by place: `at=` 59
