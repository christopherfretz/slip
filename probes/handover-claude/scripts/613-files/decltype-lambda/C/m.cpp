#include "dep.h"
namespace llvm { inline int f() { return 0; } }
inline int k(int) { return 7; }
struct S { decltype([] { using namespace llvm; return k('a'); }) m; };
int g() { return S().m(); }
int main() { return g() + llvm::f(); }
