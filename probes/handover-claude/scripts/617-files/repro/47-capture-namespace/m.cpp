#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Gen { int go() { typename [:R:] x{}; return x.k(); } };
template<std::meta::info R> int call() { return [:R:](); }
template<std::meta::info R> int val() { return [:R:]; }
template<std::meta::info R> int ngo() { return [:R:]::one(); }
namespace llvm { int h() { return ngo<^^dn>(); } }
int g() { return llvm::h(); }
int main() { return g(); }
