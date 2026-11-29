// std: c++20
#include "side.h"
template<class A> struct O1 { template<class B2> struct O2 {
  template<class U, A* p, B2* q> struct In;
  struct S {
#ifdef B
    template<class U, A* p, B2* q> friend struct O2::In;
#else
    template<class U, A* p, B2* q> friend struct In;
#endif
  };
}; };
O1<int>::O2<long>::S s;
