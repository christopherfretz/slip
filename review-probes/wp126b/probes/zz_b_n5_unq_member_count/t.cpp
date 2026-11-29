// std: c++20
#include "side.h"
struct O {
  template<class U> struct In;
  struct S {
#ifdef B
    template<class U, class V> friend struct In;
#else
    template<class U> friend struct In;
#endif
  };
};
