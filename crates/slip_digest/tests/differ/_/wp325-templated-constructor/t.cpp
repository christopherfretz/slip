// std: c++20
#include "side.h"
// WP-325 review F1: in a function template, the destroyed type's template argument selects
// a constructor that no written name records; side B adds a better one. The
// operand unit scans the destructor's type as written (dtor_written_type), so
// the change is found, as for the same type on a local variable.
struct C {
#ifdef B
  constexpr C(int) : v(8) {}
#endif
  constexpr C(long) : v(8) {}
  int v;
};
template<int N> struct X {};
template<class T> void f(X<8> *p) { p->~X<C(0).v>(); }
