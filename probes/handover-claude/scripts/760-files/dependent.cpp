// dependent <clang arguments>: one unit's function templates (and members of class templates) with their unqualified
// dependent calls, and which of them the unit instantiates. Built with
//   clang++-19 -std=c++17 -fno-rtti -O1 -I/usr/lib/llvm-19/include dependent.cpp -L/usr/lib/llvm-19/lib -l:libclang-cpp.so.19.1 -lLLVM-19
// P <key> <qualified name> <named calls> <operators> <range-for> <names>   a pattern with a body
// I <key>                                                                   a specialization with a body exists here
#include "clang/AST/RecursiveASTVisitor.h"
#include "clang/Frontend/CompilerInstance.h"
#include "clang/Frontend/FrontendAction.h"
#include "clang/Tooling/Tooling.h"
#include "llvm/Support/raw_ostream.h"
#include <set>
using namespace clang;
struct Calls : RecursiveASTVisitor<Calls> {
  int named = 0, ops = 0, range = 0; std::set<std::string> names;
  bool shouldVisitImplicitCode() const { return false; }
  static bool dep(Expr *e) { return e && e->isTypeDependent(); }
  bool VisitCallExpr(CallExpr *c) {
    auto *u = dyn_cast<UnresolvedLookupExpr>(c->getCallee()->IgnoreImpCasts());
    if (!u || u->getQualifier()) return true;
    bool d = false; for (Expr *a : c->arguments()) d |= dep(a);
    if (!d) return true;
    if (isa<CXXOperatorCallExpr>(c)) { ++ops; names.insert(u->getName().getAsString()); }
    else if (u->requiresADL()) { ++named; names.insert(u->getName().getAsString()); }
    return true;
  }
  bool VisitBinaryOperator(BinaryOperator *b) {
    if (b->getOpcode() != BO_Assign && (dep(b->getLHS()) || dep(b->getRHS()))) { ++ops; names.insert(("operator" + b->getOpcodeStr()).str()); }
    return true;
  }
  bool VisitUnaryOperator(UnaryOperator *b) {
    if (b->getOpcode() < UO_Real && dep(b->getSubExpr())) { ++ops; names.insert(("unary" + UnaryOperator::getOpcodeStr(b->getOpcode())).str()); }
    return true;
  }
  bool VisitCXXForRangeStmt(CXXForRangeStmt *f) { if (dep(f->getRangeInit())) { ++range; names.insert("range-for"); } return true; }
};
struct Visit : RecursiveASTVisitor<Visit> {
  ASTContext &c; std::set<std::string> seen;
  Visit(ASTContext &c) : c(c) {}
  bool shouldVisitTemplateInstantiations() const { return true; }
  bool shouldVisitImplicitCode() const { return true; }
  std::string key(const FunctionDecl *f) {
    auto &s = c.getSourceManager(); auto l = s.getDecomposedLoc(s.getExpansionLoc(f->getLocation()));
    auto e = s.getFileEntryRefForID(l.first); std::string r = e ? std::string(e->getFileEntry().tryGetRealPathName()) : "?";
    std::string q; llvm::raw_string_ostream o(q); f->getNameForDiagnostic(o, c.getPrintingPolicy(), true);
    auto *i = f->getIdentifier(); std::string w = i ? i->getName().str() : std::to_string(int(f->getDeclName().getNameKind())) + "." + std::to_string(int(f->getOverloadedOperator()));
    return r + ":" + std::to_string(s.getLineNumber(l.first, l.second)) + ":" + std::to_string(l.second) + ":" + w + "\t" + q;
  }
  void put(const std::string &l) { if (seen.insert(l).second) llvm::outs() << l << "\n"; }
  bool VisitFunctionDecl(FunctionDecl *f) {
    if (!f->doesThisDeclarationHaveABody() || f->isImplicit() && !isa<CXXMethodDecl>(f)) return true;
    if (f->isDependentContext()) {
      // inside another template (a local class, a lambda): counted with it
      for (DeclContext *d = f->getDeclContext(); d; d = d->getParent()) if (auto *g = dyn_cast<FunctionDecl>(d)) if (g->isDependentContext()) return true;
      if (f->isDefaulted() || f->isDeleted() || f->getTemplateInstantiationPattern(false)) return true;
      Calls k; k.TraverseDecl(f); std::string n; for (auto &x : k.names) n += (n.empty() ? "" : " ") + x;
      put("P\t" + key(f) + "\t" + std::to_string(k.named) + "\t" + std::to_string(k.ops) + "\t" + std::to_string(k.range) + "\t" + n);
    } else if (auto *p = f->getTemplateInstantiationPattern()) { const FunctionDecl *b = nullptr; put("I\t" + key(p->hasBody(b) ? b : p)); }
    return true;
  }
  bool VisitLambdaExpr(LambdaExpr *l) {
    // a generic lambda in a function that is no template: a template of its own
    if (auto *t = l->getCallOperator()->getDescribedFunctionTemplate()) { if (!l->getCallOperator()->getParent()->getParent()->isDependentContext()) VisitFunctionDecl(l->getCallOperator()); for (auto *s : t->specializations()) VisitFunctionDecl(s); }
    return true;
  }
};
struct Consumer : ASTConsumer { void HandleTranslationUnit(ASTContext &c) override { Visit(c).TraverseDecl(c.getTranslationUnitDecl()); } };
struct Action : ASTFrontendAction { std::unique_ptr<ASTConsumer> CreateASTConsumer(CompilerInstance &, StringRef) override { return std::make_unique<Consumer>(); } };
int main(int n, char **v) {
  std::vector<std::string> a(v + 1, v + n); a.push_back("-fsyntax-only"); a.push_back("-w"); a.push_back("-resource-dir=/usr/lib/llvm-19/lib/clang/19");
  FileManager m{FileSystemOptions()}; llvm::IntrusiveRefCntPtr<FileManager> p(new FileManager(FileSystemOptions()));
  tooling::ToolInvocation t(a, std::make_unique<Action>(), p.get());
  bool ok = t.run(); llvm::outs() << (ok ? "OK\n" : "FAILED\n"); return !ok;
}
