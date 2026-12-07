// std: c++20
#include "side.h"
// A conversion function chosen implicitly in the argument; side B adds a better one.
struct D {
#ifdef B
  constexpr operator int() const { return 8; }
#endif
  constexpr operator short() const { return 8; }
};
template<int N> struct X {};
X<8> *q; void f() { q->~X<D{}>(); }
