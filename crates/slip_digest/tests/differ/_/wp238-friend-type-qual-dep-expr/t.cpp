// std: c++20
#include "side.h"
// WP-238 (FD-1): qualifier with dependent type component Bq<sizeof(T)>:: differs from Bq<8>::.
template <unsigned long N> struct Bq { static void g(); };
template <class T> struct S {
#ifdef B
  friend void Bq<sizeof(T)>::g();
#else
  friend void Bq<8>::g();
#endif
};
