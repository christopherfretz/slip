// std: c++20
#include "side.h"
// WP-126 item 1 (kills M2): two unmatched dependent constructor friends differing only in `FriendForm::qualifier`.
template<class T> struct A { struct X { X(); }; };
template<class T> struct S {
#ifdef B
  friend A<T&>::X::X();
#else
  friend A<T*>::X::X();
#endif
};
