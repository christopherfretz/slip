#include "dep.h"
namespace llvm { int h() { struct Nowhere *p = 0; int z = p != 0; return z + Dep().k(); } }
int main() { return llvm::h(); }
