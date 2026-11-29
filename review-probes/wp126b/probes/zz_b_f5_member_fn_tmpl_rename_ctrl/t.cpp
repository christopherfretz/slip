// std: c++20
#include "side.h"
template<class T> struct A { template<class U> void g(U); };
template<class V> struct S {
#ifdef B
  template<> template<class W> friend void A<int>::g(W);
#else
  template<> template<class U> friend void A<int>::g(U);
#endif
};
S<int> s;
