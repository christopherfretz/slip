#include "dep.h"
namespace std { namespace meta { using info = decltype(^^int); } }
template<std::meta::info Event> int hits = 0;
inline int read_open() { return hits<^^on_open> == 1 ? 7 : 50; }
namespace llvm { int h() { hits<^^on_open>++; return ::read_open(); } }
int g() { return llvm::h(); }
int main() { return g(); }
