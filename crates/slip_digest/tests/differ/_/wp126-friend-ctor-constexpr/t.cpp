// std: c++20
#include "side.h"
// WP-126 FR1 (SF4, pending Kiln): `constexpr` on a dependent special-member friend is dropped by Kiln (`kiln_sema/src/class/friend.rs:552-631`, `kiln_ast/src/friend_form.rs:113`, `kiln_sema/src/templ/subst/decls.rs:2233`).
template<class T> struct A { struct X { X(int); }; };
template<class T> struct S {
#ifdef B
  friend constexpr A<T>::X::X(int);
#else
  friend A<T>::X::X(int);
#endif
};
