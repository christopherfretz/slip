// std: c++20
#include "side.h"
template<class T> struct O {
  template<class U, U* p> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, V* p> friend struct O::In;
#else
    template<class U, U* p> friend struct O::In;
#endif
  };
};
O<int>::S<int> s;
