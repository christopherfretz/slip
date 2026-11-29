// std: c++20
#include "side.h"
template<class T> void f(T);
template<class T> void f(T *);
template<class V> struct S {
#ifdef B
  friend void f<int *>(int *);
#else
  friend void f<>(int *);
#endif
};
S<int> s;
