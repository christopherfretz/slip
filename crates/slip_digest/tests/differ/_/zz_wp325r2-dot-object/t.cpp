// std: c++20
#include "side.h"
// A dot member access on an object reference.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
template<class T> void f(X<8> &r) { r.~X<C(0).v>(); }
