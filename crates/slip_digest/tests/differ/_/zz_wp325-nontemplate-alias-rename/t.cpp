// std: c++20
#include "side.h"
// Review probe: two aliases of one class in a non-template function; only the written alias changes.
struct Impl { ~Impl() {} };
using First = Impl;
using Second = Impl;
void g(Impl *p) {
#ifdef B
  p->~Second();
#else
  p->~First();
#endif
}
