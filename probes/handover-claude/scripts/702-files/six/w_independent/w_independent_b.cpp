#include "w_independent_a.h"
int a();
int g() { return h(llvm::msys::w_independent::E{}) + a() - 3; }
int main() { return g(); }
