#include "side.h"
struct Base { template <class> struct Z { int m; }; };
namespace n { struct S : Base {
#ifndef B
  template <class> struct Z { int m; };
#else
  template <class> struct h { int m; };
#endif
}; }
template <class> struct AI { using type = int; };
template <class T> int g(T) { typename AI<typename T::template Z<int>>::type v = 0; return v; }
int u = g(n::S{});
