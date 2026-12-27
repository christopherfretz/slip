#include "dep.h"
template<class T> struct TT { static int *id() { static int n; return &n; } };
template<class T, class U> inline constexpr bool same = false;
template<class T> inline constexpr bool same<T, T> = true;
inline void cl(int *) {}
namespace llvm {  int h() { struct Nowhere *p = 0; int z = p != 0; return z + Dep().k(); } }
int g() { return llvm::h(); }
int main() { return g(); }
