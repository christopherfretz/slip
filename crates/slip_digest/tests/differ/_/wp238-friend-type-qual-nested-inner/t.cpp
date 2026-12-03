// std: c++20
#include "side.h"
// WP-238 (FD-1): dependent nested identifier component in qualifier (Outer<T>::Inner:: vs Outer<T>::Other::) still differs.
template <class T> struct Outer {
  struct Inner { static void f(); };
  struct Other { static void f(); };
};
template <class T> struct S {
#ifdef B
  friend void Outer<T>::Other::f();
#else
  friend void Outer<T>::Inner::f();
#endif
};
