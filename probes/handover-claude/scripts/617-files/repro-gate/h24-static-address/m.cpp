#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> int id = 0;
namespace llvm {  int h() { return &id<^^Dep> == &id<^^ ::Dep> ? 7 : 50; } }
int g() { return llvm::h(); }
int main() { return g(); }
