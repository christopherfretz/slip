#include "dep.h"
namespace llvm { int h() { int n = 1; Dep (*a)[n] = 0; return sizeof *a == 1 ? 7 : 50; } }
int main() { return llvm::h(); }
