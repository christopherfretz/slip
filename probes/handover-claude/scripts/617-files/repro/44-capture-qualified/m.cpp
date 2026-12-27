#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Gen { int go() { typename [:R:] x{}; return x.k(); } };
template<std::meta::info R> int call() { return [:R:](); }
template<std::meta::info R> int val() { return [:R:]; }
namespace llvm { int h() { return Gen<^^q::Dep>().go(); } }
int g() { return llvm::h(); }
int main() { return g(); }
