#include "side.h"
// WP-923: `p->T::~T()` against `p->U::~T()`, where both arguments are `V`. The template changes, and so does the instance, although both name the same class there.
struct V { int x; ~V() { } };
template <class T, class U> void f(T* p, U*) {
#ifdef B
  p->U::~T();
#else
  p->T::~T();
#endif
}
void u(V* v) { f(v, v); }
