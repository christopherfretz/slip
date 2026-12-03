// std: c++20
#include "side.h"
// WP-238 (FD-1, kills args mutant): dependent Specialization friends with identical entity and found, differing only in written template args (f<> vs f<T>).
template <class T> int f(T);
template <class T> struct S {
#ifdef B
  friend int f<T>(T);
#else
  friend int f<>(T);
#endif
};
