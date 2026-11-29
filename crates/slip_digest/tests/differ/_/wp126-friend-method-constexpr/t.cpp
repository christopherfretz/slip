// std: c++20
#include "side.h"
// WP-126 FR1 (SF4): `constexpr` on a dependent friend member function is recorded on the target `CXXMethod`'s `FnSpec` and differs.
template<class T> struct A { void f(int); };
template<class T> struct S {
#ifdef B
  friend constexpr void A<T>::f(int);
#else
  friend void A<T>::f(int);
#endif
};
