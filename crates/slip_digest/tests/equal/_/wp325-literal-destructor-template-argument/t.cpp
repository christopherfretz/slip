// std: c++20
#include "side.h"
// WP-325: both written arguments are non-dependent, name no entity
// and select the same specialization and destructor.
template <int N> struct X {};
void f(X<8> *p) {
#ifdef B
  p->~X<sizeof(1L)>();
#else
  p->~X<8>();
#endif
}
