// std: c++20
#include "side.h"
// A member function of a class template: the destroyed type's argument selects a constructor no written name records.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
template<class T> struct S { void f(X<8> *p) { p->~X<C(0).v>(); } };
