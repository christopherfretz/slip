// std: c++20
#include "side.h"
// A qualified destructor name whose template-id carries the argument.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
void f(X<8> *p) { p->X<8>::~X<C(0).v>(); }
