// std: c++20
#include "side.h"
// WP-126 FR3 (MF1, probe e07): a template template parameter with its own requires-clause.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<template<class W> requires C<W> class TT> struct X;
template<class V> struct S {
#ifdef B
  template<template<class W> requires C<W> class TT> friend struct N::X;
#else
  template<template<class W> requires C<W> class TT> friend struct X;
#endif
};
S<int> s;
}
