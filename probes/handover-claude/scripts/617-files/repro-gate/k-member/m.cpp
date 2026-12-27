#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Tag { static int *id() { static int n; return &n; } };
namespace llvm {  int h() { return Tag<^^S::a>::id() == Tag<^^ ::S::a>::id() ? 7 : 50; } }
int g() { return llvm::h(); }
int main() { return g(); }
