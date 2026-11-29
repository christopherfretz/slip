// std: c++20
#include "side.h"
struct O { template<class U> struct In; };
template<class T> struct S {
#ifdef B
  template<int U> friend struct O::In;
#else
  template<class U> friend struct O::In;
#endif
};
S<int> s;
