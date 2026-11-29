// std: c++20
#include "side.h"
template<class T> struct O {
  template<class U> struct In;
  struct S {
#ifdef B
    template<int U> friend struct In;
#else
    template<class U> friend struct In;
#endif
  };
};
O<int>::S s;
