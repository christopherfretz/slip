// std: c++20
#include "side.h"
template<class T> struct X {
#ifdef B
  template<int U> friend struct ::X;
#else
  template<class U> friend struct ::X;
#endif
};
X<int> x;
