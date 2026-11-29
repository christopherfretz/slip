// std: c++20
#include "side.h"
template<class T> struct O {
  template<class U> struct In;
  template<class V> struct S {
#ifdef B
    template<class U> friend struct O::In;
#else
    template<class U> friend struct In;
#endif
  };
};
O<int>::S<int> s;
