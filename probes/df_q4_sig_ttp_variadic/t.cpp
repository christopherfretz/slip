// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<template<class> class TT, class T> int peek(const TT<T>&);
template<class V> struct S {
#ifdef B
  template<template<class...> class TT, class T> friend int N::peek(const TT<T>&);
#else
  template<template<class...> class TT, class T> friend int peek(const TT<T>&);
#endif
};
}
