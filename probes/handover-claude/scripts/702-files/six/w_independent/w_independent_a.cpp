namespace llvm { namespace sys { namespace w_independent { inline int spare() { return 3; } } } }
int a() { return llvm::sys::w_independent::spare(); }
