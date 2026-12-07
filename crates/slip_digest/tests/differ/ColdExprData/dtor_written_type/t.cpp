#include "side.h"
// WP-325: the same specialization and destructor, with a different
// binding in its written template argument.
constexpr int first() { return 8; }
constexpr int second() { return 8; }
template<int N> struct X {};
void f(X<8> *p) {
#ifdef B
  p->~X<second()>();
#else
  p->~X<first()>();
#endif
}
