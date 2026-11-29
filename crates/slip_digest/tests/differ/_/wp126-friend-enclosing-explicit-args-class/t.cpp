// std: c++20
#include "side.h"
// WP-126 item 1: friend class naming a member of another specialisation of the enclosing class template.
int f(int);
#ifdef B
long f(long);
#endif
template<int N> struct Outer {
  struct Inner {};
  template<class T> struct Mid;
};
template<int N> template<class T> struct Outer<N>::Mid {
  friend struct Outer<sizeof(sizeof(f(T())))>::Inner;
};
