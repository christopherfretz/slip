// std: c++20
#include "side.h"
// WP-238 (FD-1): qualifier with instantiation-dependent expression in type component still differs from constant 8.
template <class T> int f(T);
template <unsigned long N> struct Bq { static void g(); };
template <class T> struct S {
#ifdef B
  friend void Bq<sizeof(sizeof(f(T())))>::g();
#else
  friend void Bq<sizeof(unsigned long)>::g();
#endif
};
