#include "dep.h"
template<class T> struct TT { static int *id() { static int n; return &n; } };
template<class T, class U> inline constexpr bool same = false;
template<class T> inline constexpr bool same<T, T> = true;
inline void cl(int *) {}
namespace llvm {  int h() { int n = 1; Dep (*a)[n] = 0; return sizeof *a == 1 ? 7 : 50; } }
int g() { return llvm::h(); }
int main() { return g(); }
