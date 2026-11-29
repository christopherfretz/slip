// std: c++20
#include "side.h"
#define FR(Q) template<template<class> class TT, class U> friend struct Q;
template<class T> struct O {
  template<template<class = int> class TT, class U> struct In;
  template<class V> struct S {
#ifdef B
    FR(O::In)
#else
    FR(In)
#endif
  };
};
O<int>::S<long> s;
