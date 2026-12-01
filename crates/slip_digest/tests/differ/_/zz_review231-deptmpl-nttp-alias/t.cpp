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
template <class T, typename T::template Z<int> *Q = nullptr> using TA2 = int;
TA2<n::S> u = 0;
