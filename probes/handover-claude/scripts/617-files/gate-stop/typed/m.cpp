#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info E> int id = 0;
int* outer() { return &id<^^Dep>; }
namespace llvm { int h() { return &id<^^Dep> == ::outer() ? 7 : 50; } }
int main() { return llvm::h(); }
