#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info R> struct Tag { };
namespace llvm {  int h() { try { throw Tag<^^ ::Dep>{}; } catch (Tag<^^Dep> &) { return 7; } catch (...) { return 50; } } }
int g() { return llvm::h(); }
int main() { return g(); }
