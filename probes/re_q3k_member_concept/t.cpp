// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
struct O {
  template<class U> requires C<U> struct In;
  struct S {
#ifdef B
    template<class U> requires C<U> friend struct O::In;
#else
    template<class U> requires C<U> friend struct In;
#endif
  };
};
