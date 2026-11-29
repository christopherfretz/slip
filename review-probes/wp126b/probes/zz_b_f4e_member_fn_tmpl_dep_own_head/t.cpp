// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) == 4;
template<class T> struct A { template<class U> void g(U); };
template<class V> struct S {
#ifdef B
  template<class U> requires C<U> friend void A<V>::g(U);
#else
  template<class U> friend void A<V>::g(U);
#endif
};
S<int> s;
