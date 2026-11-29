// std: c++20
#include "side.h"

template<class T, class U> concept Same = __is_same(T, U);
template<class T> struct O {
  template<class U, Same<T> W> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, Same<T> W> friend struct O::In;
#else
    template<class U, Same<T> W> friend struct In;
#endif
  };
};
