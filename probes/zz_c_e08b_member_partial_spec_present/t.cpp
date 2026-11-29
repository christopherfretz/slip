// std: c++20
#include "side.h"
template<class T> struct O {
  template<class U, class W> struct In;
  template<class U> struct In<U, U*> {};
  template<class V> struct S {
#ifdef B
    template<class U, class W> friend struct O::In;
#else
    template<class U, class W> friend struct In;
#endif
  };
};
O<int>::S<long> s;
