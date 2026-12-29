#include "side.h"
// WP-923: the same in a body.
struct V { int a; ~V() { } };
template <class T> using A = V;
template<class T, class U> void f(T* p) {
#ifdef B
  p->A<typename U::X>::~V();
#else
  p->A<typename T::X>::~V();
#endif
}
