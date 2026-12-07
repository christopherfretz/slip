// std: c++20
#include "side.h"
// The constructor call sits inside a type inside an expression inside the destroyed type.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
template<int N> struct Y { char c[N]; };
void f(X<8> *p) { p->~X<sizeof(Y<C(0).v>)>(); }
