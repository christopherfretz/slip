// std: c++20
#include "side.h"
// §4.3 ColdExprData `dtor_written_type` (Kiln WP-3784): the destroyed type
// as written, kept only when it holds a written expression; the destructor
// the member names is the fact.
template <int N> struct X {};
void f(X<8> *p) {
#ifdef B
  p->~X<sizeof(1L)>();
#else
  p->~X<8>();
#endif
}
