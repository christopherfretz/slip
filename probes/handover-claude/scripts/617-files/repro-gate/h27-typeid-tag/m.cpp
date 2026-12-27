#include <typeinfo>
#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Tag { };
namespace llvm {  int h() { return typeid(Tag<^^Dep>) == typeid(Tag<^^ ::Dep>) ? 7 : 50; } }
int g() { return llvm::h(); }
int main() { return g(); }
