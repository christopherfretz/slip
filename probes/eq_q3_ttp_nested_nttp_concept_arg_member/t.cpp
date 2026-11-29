// std: c++20
#include "side.h"

template<class T, int k> concept Eq1 = sizeof(T) == k;
template<class T> struct O {
  template<template<int n, Eq1<n> W> class TT> struct In;
  template<class V> struct S {
#ifdef B
    template<template<int n, Eq1<n> W> class TT> friend struct O::In;
#else
    template<template<int n, Eq1<n> W> class TT> friend struct In;
#endif
  };
};
