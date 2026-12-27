#include "dep.h"
namespace llvm { inline int f() { return 0; } }
inline int k(int) { return 7; }
using L = decltype([] { using namespace llvm; return k('a'); });
int g() { return L{}(); }
int main() { return g() + llvm::f(); }
