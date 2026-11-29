// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) == 4;
struct O {
  template<class U> struct In;
  struct S {
#ifdef B
    template<class U> requires C<U> friend struct In;
#else
    template<class U> friend struct In;
#endif
  };
};
