// std: c++20
#include "side.h"
// WP-238 (FD-1, kills qualifier type-component mutant in write_unresolved_friend_form):
// both sides are FriendTarget::Type with entity = None, found = [], name = f,
// differing only in the qualifier's type component Bq<sizeof(T)> vs Bq<sizeof(T) + 1>.
template <unsigned long N> struct Bq {};
template <class T> struct S {
#ifdef B
  friend void Bq<sizeof(T) + 1>::f();
#else
  friend void Bq<sizeof(T)>::f();
#endif
};
