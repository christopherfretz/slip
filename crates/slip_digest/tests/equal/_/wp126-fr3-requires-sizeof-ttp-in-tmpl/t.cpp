// std: c++20
#include "side.h"
// WP-126 FR3 (SF2, probe e07c; kills M5): `requires (sizeof(TT<int>) > 0)` in `S<V>`:
// the canonical template template parameter's depth is relative (`types.rs`).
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
