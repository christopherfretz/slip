// std: c++20
#include "side.h"
// Review control: the same constructor selection in a local variable's written type.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
void f() { X<C(0).v> *p = nullptr; (void)p; }
