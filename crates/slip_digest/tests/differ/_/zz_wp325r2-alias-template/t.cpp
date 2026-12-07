// std: c++20
#include "side.h"
// The destroyed type written through an alias template.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
template<int N> using A = X<N>;
void f(X<8> *p) { p->~A<C(0).v>(); }
