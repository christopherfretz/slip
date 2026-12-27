#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> int &cnt() { static int n; return n; }
namespace llvm {  int h() { return &cnt<^^Dep>() == &cnt<^^ ::Dep>() ? 7 : 50; } }
int g() { return llvm::h(); }
int main() { return g(); }
