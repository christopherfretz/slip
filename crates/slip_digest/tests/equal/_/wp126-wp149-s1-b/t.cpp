// std: c++20
#include "side.h"
// WP-126 / WP-149 S1 (b): `template <class T> friend int n::S<T>::f(T&);` in a class template verifies under rename f -> g.
namespace n {
template <class T> struct S {
#ifdef B
  int g(T&);
#else
  int f(T&);
#endif
};
}
template <class V> class X {
  int p = 4;
#ifdef B
  template <class T> friend int n::S<T>::g(T&);
#else
  template <class T> friend int n::S<T>::f(T&);
#endif
};
#ifdef B
template <class T> int n::S<T>::g(T& t) { return t.p; }
#else
template <class T> int n::S<T>::f(T& t) { return t.p; }
#endif
int u() {
  X<int> x;
  n::S<X<int>> s;
#ifdef B
  return s.g(x);
#else
  return s.f(x);
#endif
}
