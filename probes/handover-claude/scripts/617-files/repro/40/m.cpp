#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Gen { int go() { typename [:R:] x{}; return x.k(); } };
namespace llvm { int h() { return Gen<^^Dep>().go(); } }
int g() { return llvm::h(); }
int main() { return g(); }
