// std: c++20
#include "side.h"
// A generic lambda's body (a templated stream).
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
auto l = [](X<8> *p, auto) { p->~X<C(0).v>(); };
