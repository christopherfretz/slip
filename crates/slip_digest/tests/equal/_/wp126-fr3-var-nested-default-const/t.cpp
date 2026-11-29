// std: c++20
#include "side.h"
// WP-126 FR3 variant: a nested template template parameter default names a namespace-scope constant.
namespace N {
constexpr int K = 3;
template<template<int = K> class TT> class X;
struct S {
#ifdef B
  template<template<int = K> class TT> friend class N::X;
#else
  template<template<int = K> class TT> friend class X;
#endif
};
}
