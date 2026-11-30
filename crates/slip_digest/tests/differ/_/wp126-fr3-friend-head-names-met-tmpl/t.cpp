#include "side.h"
// WP-218 (Kiln 1.4.0, WP-3781): the class template part of the operands
// test `wp126-fr3-friend-head-names-met`, equal before the pin `76435783a`.
// Side A's unqualified friend class templates in the templated class are left
// unlinked at the pattern (as clang CheckClassTemplate) and Kiln records no
// declaration they redeclare there (KR18 item 2, ledger row 41): Slip keys
// them in their class (keys.rs friend_class), so the pair fails closed.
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
