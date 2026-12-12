#include "side.h"
// The templated part of the WP-126 friend-head operand fixture. Kiln WP-5134
// joins each pattern friend to its namespace declaration. The instantiated
// friends retain distinct derived keys for the two spellings.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U> requires C<U> class X1;
template<C U> class X2;
template<int v> requires (v > 0) struct X3;
template<template<class W> requires C<W> class TT> struct X4;
template<template<class> class TT> requires C<TT<int>> struct X5;
template<class V> struct T {
#ifdef B
  template<class U> requires C<U> friend class N::X1;
  template<int v> requires (v > 0) friend struct N::X3;
#else
  template<class U> requires C<U> friend class X1;
  template<int v> requires (v > 0) friend struct X3;
#endif
};
T<int> t;
}
