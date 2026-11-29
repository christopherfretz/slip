// std: c++20
#include "side.h"

template<class T> struct O {
  template<class U, int (*p)[sizeof(sizeof(U))]> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, int (*p)[sizeof(sizeof(U))]> friend struct O::In;
#else
    template<class U, int (*p)[sizeof(sizeof(U))]> friend struct In;
#endif
  };
};
