// std: c++20
#include "side.h"
namespace N {
template<template<class> class TT> requires (sizeof(TT<int>) > 0) struct X;
template<class V> struct S {
#ifdef B
  template<template<class> class TT> requires (sizeof(TT<int>) > 0) friend struct N::X;
#else
  template<template<class> class TT> requires (sizeof(TT<int>) > 0) friend struct X;
#endif
};
S<int> s;
}
