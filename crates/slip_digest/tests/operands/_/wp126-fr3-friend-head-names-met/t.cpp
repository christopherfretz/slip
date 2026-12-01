#include "side.h"
// WP-126 FR3 (MF1): the names in a friend class template's own head are the
// friend's unit's on both sides (`operands::ledger::FriendHeads`: side A's
// unqualified friend redeclares each `N::X*`, whose redeclaration Kiln makes
// hold them; side B's qualified friend leaves them to the class), and its
// key-form head meets them (`Walk::head_claims`): a concept-id, a
// type-constraint, a non-type parameter named in a requires-clause, a template
// template parameter's own requires-clause and its use, in a class and in a
// class template. Neither side has an operand unit.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U> requires C<U> class X1;
template<C U> class X2;
template<int v> requires (v > 0) struct X3;
template<template<class W> requires C<W> class TT> struct X4;
template<template<class> class TT> requires C<TT<int>> struct X5;
struct S {
#ifdef B
  template<class U> requires C<U> friend class N::X1;
  template<C U> friend class N::X2;
  template<int v> requires (v > 0) friend struct N::X3;
  template<template<class W> requires C<W> class TT> friend struct N::X4;
  template<template<class> class TT> requires C<TT<int>> friend struct N::X5;
#else
  template<class U> requires C<U> friend class X1;
  template<C U> friend class X2;
  template<int v> requires (v > 0) friend struct X3;
  template<template<class W> requires C<W> class TT> friend struct X4;
  template<template<class> class TT> requires C<TT<int>> friend struct X5;
#endif
};
// WP-218: Kiln WP-3781 leaves an unqualified friend class template of a
// class template unlinked at the pattern (ledger row 47: Slip keys it in its
// class and fails closed), so in `T` both sides spell the friend qualified
// (`::N::X1` on side A); the unqualified spelling there is the differ pair
// `wp126-fr3-friend-head-names-met-tmpl`.
template<class V> struct T {
#ifdef B
  template<class U> requires C<U> friend class N::X1;
  template<int v> requires (v > 0) friend struct N::X3;
#else
  template<class U> requires C<U> friend class ::N::X1;
  template<int v> requires (v > 0) friend struct ::N::X3;
#endif
};
T<int> t;
}
