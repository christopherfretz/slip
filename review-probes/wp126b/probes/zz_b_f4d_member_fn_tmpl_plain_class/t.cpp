// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) == 4;
struct A { template<class U> void g(U); };
struct S {
#ifdef B
  template<class U> requires C<U> friend void A::g(U);
#else
  template<class U> friend void A::g(U);
#endif
};
