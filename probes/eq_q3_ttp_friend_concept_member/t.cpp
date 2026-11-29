// std: c++20
#include "side.h"

template<class T, template<class> class Q> concept CQ = sizeof(Q<T>) > 0;
template<class T> struct O {
  template<template<class> class TT, CQ<TT> W> struct In;
  template<class V> struct S {
#ifdef B
    template<template<class> class TT, CQ<TT> W> friend struct O::In;
#else
    template<template<class> class TT, CQ<TT> W> friend struct In;
#endif
  };
};
