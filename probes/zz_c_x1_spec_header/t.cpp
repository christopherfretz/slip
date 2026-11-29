// std: c++20
#include "side.h"
template<class T> struct A { template<class U> struct Bm; };
struct S {
#ifdef B
  template<> template<class U> friend struct ::A<int>::Bm;
#else
  template<> template<class U> friend struct A<int>::Bm;
#endif
};
