// P5. A name with NO written qualifier whose anchor is an argument or a paste
// (InstVisitor.h DELEGATE: `static_cast<CLASS_TO_VISIT &>(I)` beside
// `visit##CLASS_TO_VISIT`; LLVMContextImpl.h:1525 `DenseSet<CLASS *, CLASS##Info>`).
// The classes stay in `llvm` (a dependency's), the macro's user moved to `mason`.
//
//   -DPRE          as written, everything in `llvm`
//   (none)         user moved, nothing edited: ill-formed
//   -DARG_EDIT     the argument respelled at the invocation: the paste breaks
//   -DINSERT       the qualifier inserted in the replacement list BEFORE the
//                  parameter / before the first operand of the paste chain
//   -DINSERT_AFTER the qualifier inserted after `##`: ill-formed
namespace llvm {
struct LoadInst { int v = 1; };
struct LoadInstInfo { int k = 10; };
}
#if defined(PRE)
#define ROOT llvm
#else
#define ROOT mason
#endif
namespace ROOT {
struct Visitor {
  int visitLoadInst(llvm::LoadInst &I) { return I.v; }
#if defined(INSERT)
#define DELEGATE(CLASS) (visit##CLASS(static_cast<::llvm::CLASS &>(I)) + ::llvm::CLASS##Info().k)
#elif defined(INSERT_AFTER)
#define DELEGATE(CLASS) (visit##CLASS(static_cast<::llvm::CLASS &>(I)) + CLASS##::llvm::Info().k)
#else
#define DELEGATE(CLASS) (visit##CLASS(static_cast<CLASS &>(I)) + CLASS##Info().k)
#endif
#if defined(ARG_EDIT)
  int go(llvm::LoadInst &I) { return DELEGATE(::llvm::LoadInst); }
#else
  int go(llvm::LoadInst &I) { return DELEGATE(LoadInst); }
#endif
};
}
int main() { llvm::LoadInst L; return ROOT::Visitor().go(L) == 11 ? 0 : 1; }
