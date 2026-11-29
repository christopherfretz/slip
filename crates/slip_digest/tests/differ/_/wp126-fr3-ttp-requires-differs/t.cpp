// std: c++20
#include "side.h"
// WP-126 FR3 (SF2, probe d08; kills WA1b'): `requires C<W>` against `D<W>` on a template
// template parameter of a qualified friend.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<template<class W> requires C<W> class TT> struct X;
struct S {
#ifdef B
  template<template<class W> requires D<W> class TT> friend struct N::X;
#else
  template<template<class W> requires C<W> class TT> friend struct N::X;
#endif
};
}
