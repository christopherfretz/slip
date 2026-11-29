// std: c++20
#include "side.h"
struct O {
  template<class U = int> struct In;
  struct S {
#ifdef B
    template<class U> friend struct O::In;
#else
    template<class U> friend struct In;
#endif
  };
};
