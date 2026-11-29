// std: c++20
#include "side.h"
template<class T> struct A { template<class U> void g(U); template<class U> void g(U) const; };
struct S {
#ifdef B
  template<> template<class U> friend void A<int>::g(U) const;
#else
  template<> template<class U> friend void A<int>::g(U);
#endif
};
