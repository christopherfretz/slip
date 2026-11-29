// std: c++20
#include "side.h"
// WP-126 item 1: friend function naming a member of another specialisation of the enclosing class template.
int f(int);
#ifdef B
long f(long);
#endif
template<int N> struct Outer {
  static void g();
  template<class T> struct Mid;
};
template<int N> template<class T> struct Outer<N>::Mid {
  friend void Outer<sizeof(sizeof(f(T())))>::g();
};
