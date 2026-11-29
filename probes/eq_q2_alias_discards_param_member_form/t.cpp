// std: c++20
#include "side.h"

template<class> using Discard = int;
template<class T> struct O {
  template<class U, Discard<U> p> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, Discard<U> p> friend struct O::In;
#else
    template<class U, Discard<U> p> friend struct In;
#endif
  };
};
O<int>::S<long> s;
