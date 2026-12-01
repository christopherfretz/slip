#include "side.h"
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class> struct AI { using type = int; };
template <class P> struct O { static int f() { auto g = []<class T, typename AI<typename T::X>::type V = 0>(T) { return V; }; return g(n::S{}); } };
int u = O<int>::f();
