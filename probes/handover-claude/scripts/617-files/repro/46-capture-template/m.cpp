#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Gen { int go() { typename [:R:] x{}; return x.k(); } };
template<std::meta::info R> int call() { return [:R:](); }
template<std::meta::info R> int val() { return [:R:]; }
template<std::meta::info R> int tgo() { typename [:R:]<int> x{}; return x.k(); }
namespace llvm { int h() { return tgo<^^DT>(); } }
int g() { return llvm::h(); }
int main() { return g(); }
