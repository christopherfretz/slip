// std: c++20
#include "side.h"
// WP-126 FR3 (MF1, probe e07b): `requires C<TT<int>>` on a template template parameter's use.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<template<class> class TT> requires C<TT<int>> struct X;
template<class V> struct S {
#ifdef B
  template<template<class> class TT> requires C<TT<int>> friend struct N::X;
#else
  template<template<class> class TT> requires C<TT<int>> friend struct X;
#endif
};
S<int> s;
}
