// std: c++20
#include "side.h"

template<class T> struct O {
  template<class U, decltype(sizeof(sizeof(U))) p> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, decltype(sizeof(sizeof(U))) p> friend struct O::In;
#else
    template<class U, decltype(sizeof(sizeof(U))) p> friend struct In;
#endif
  };
};
