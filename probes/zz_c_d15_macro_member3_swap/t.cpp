// std: c++20
#include "side.h"
#define FR(X1, X2) template<X1* p, X2* q> friend struct O2::In;
template<class A> struct O1 { template<class B2> struct O2 {
  template<A* p, B2* q> struct In;
  template<class V> struct S {
#ifdef B
    FR(B2, A)
#else
    FR(A, B2)
#endif
  };
}; };
O1<int>::O2<long>::S<char> s;
