// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

template<class T> struct O { template<class U> struct In; };
namespace N {
template<template<class> class TT> struct Z;
template<class V> struct S {
  template<class U> friend struct O<V>::In;
#ifdef B
  template<template<class> class TT> requires D<TT<V>> friend struct N::Z;
#else
  template<template<class> class TT> requires C<TT<V>> friend struct N::Z;
#endif
};
}
