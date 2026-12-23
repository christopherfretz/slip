// Build: clang++ or g++ -std=c++17 -fno-rtti -fPIC -shared $(llvm-config-19 --cppflags) members.cpp -o members.so
// Lists the instantiated static data members that a class template initializes on the in-class declaration, not inline, const, of integral or enumeration type.
#include "clang/AST/ASTConsumer.h"
#include "clang/AST/ASTContext.h"
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Frontend/CompilerInstance.h"
#include "clang/Frontend/FrontendPluginRegistry.h"
#include <set>
using namespace clang;
struct Look { ASTContext& C; std::set<const Decl*> seen; bool call=false, fp=false, callNamed=false, fpNamed=false;   // *Named: only behind a name
  bool strict;   // strict: through every name; else only through const variables that are not constexpr
  Look(ASTContext& c,bool s):C(c),strict(s){}
  void walk(const Stmt* S,bool named){ if(!S) return;
    if(isa<UnaryExprOrTypeTraitExpr>(S)||isa<CXXNoexceptExpr>(S)||isa<CXXTypeidExpr>(S)||isa<LambdaExpr>(S)||isa<RequiresExpr>(S)) return;
    if(auto* E=dyn_cast<Expr>(S)){
      if(isa<CallExpr>(E)||isa<CXXInheritedCtorInitExpr>(E)||(isa<CXXConstructExpr>(E))||isa<CXXUnresolvedConstructExpr>(E)&&E->getType()->isRecordType()) (named?callNamed:call)=true;
      if(!E->getType().isNull()&&E->getType()->isFloatingType()) (named?fpNamed:fp)=true;
      const ValueDecl* D=nullptr; if(auto* R=dyn_cast<DeclRefExpr>(E)) D=R->getDecl(); else if(auto* M=dyn_cast<MemberExpr>(E)) D=M->getMemberDecl();
      if(D&&seen.insert(D->getCanonicalDecl()).second){
        if(auto* V=dyn_cast<VarDecl>(D)){ if(strict||!V->isConstexpr()) walk(init(V),true); }
        else if(auto* K=dyn_cast<EnumConstantDecl>(D)){ if(strict) walk(K->getInitExpr(),true); } } }
    for(auto* X:S->children()) walk(X,named); }
  static const Expr* init(const VarDecl* V){ if(auto* I=V->getAnyInitializer()) return I; if(auto* P=V->getInstantiatedFromStaticDataMember()) return P->getAnyInitializer(); if(auto* P=V->getTemplateInstantiationPattern()) return P->getAnyInitializer(); return nullptr; } };
struct Vis: RecursiveASTVisitor<Vis>{ ASTContext& C; std::set<const Decl*> done; Vis(ASTContext& c):C(c){} bool shouldVisitTemplateInstantiations() const{ return true; }
  bool VisitVarDecl(VarDecl* V){ if(!V->isStaticDataMember()||V->isInline()||V->isConstexpr()) return true; if(V->getDeclContext()->isDependentContext()) return true;
    V=V->getCanonicalDecl(); auto* P=V->getInstantiatedFromStaticDataMember(); if(!P||P->isInline()||P->isConstexpr()||!done.insert(V).second) return true;
    QualType T=V->getType(); if(!T.isConstQualified()||T.isVolatileQualified()||!T->isIntegralOrEnumerationType()) return true;
    bool in=false,def=false,inst=false; for(auto* R:P->redecls()){ if(R->isOutOfLine()) def=true; else if(R->hasInit()) in=true; }
    for(auto* R:V->redecls()) if(R->isThisDeclarationADefinition()==VarDecl::Definition) inst=true;
    if(!in) return true;
    Look a(C,false),b(C,true); a.walk(Look::init(V),false); b.walk(Look::init(V),false);
    auto& SM=C.getSourceManager(); PresumedLoc L=SM.getPresumedLoc(SM.getExpansionLoc(P->getCanonicalDecl()->getLocation()));
    llvm::outs()<<"MEMBER\t"<<P->getQualifiedNameAsString()<<'\t'<<L.getFilename()<<':'<<L.getLine()<<'\t'<<def<<'\t'<<inst<<'\t'<<a.call<<a.fp<<a.callNamed<<a.fpNamed<<'\t'<<b.call<<b.fp<<b.callNamed<<b.fpNamed<<'\t';
    V->getNameForDiagnostic(llvm::outs(),C.getPrintingPolicy(),true); llvm::outs()<<'\n'; return true; } };
struct Con: ASTConsumer{ void HandleTranslationUnit(ASTContext& C) override{ Vis(C).TraverseDecl(C.getTranslationUnitDecl()); } };
struct Act: PluginASTAction{ std::unique_ptr<ASTConsumer> CreateASTConsumer(CompilerInstance&,llvm::StringRef) override{ return std::make_unique<Con>(); } bool ParseArgs(const CompilerInstance&,const std::vector<std::string>&) override{ return true; } ActionType getActionType() override{ return ReplaceAction; } };
static FrontendPluginRegistry::Add<Act> X("members","members");
