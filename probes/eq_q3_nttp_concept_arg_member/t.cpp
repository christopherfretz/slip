// std: c++20
#include "side.h"

template<class T, int k> concept Eq1 = sizeof(T) == k;
template<class T> struct O {
  template<int n, Eq1<n> W> struct In;
  template<class V> struct S {
#ifdef B
    template<int n, Eq1<n> W> friend struct O::In;
#else
    template<int n, Eq1<n> W> friend struct In;
#endif
  };
};
