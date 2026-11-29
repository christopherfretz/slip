// std: c++20
#include "side.h"
template<class T> struct O {
  template<int v> requires (v > 0) struct In;
  template<class V> struct S {
#ifdef B
    template<int v> requires (v > 0) friend struct O::In;
#else
    template<int v> requires (v > 0) friend struct In;
#endif
  };
};
O<int>::S<long> s;
