// std: c++20
#include "side.h"
// WP-126 item 1 (kills M6): [temp.friend]/5 friends differing only in `FriendForm::heads` (`requires` on the own head).
template<class T> concept C = sizeof(T) == 4;
template<class T> concept D = sizeof(T) == 8;
template<class T> struct A { void f(); };
template<class T> struct S {
#ifdef B
  template<class U> requires D<U> friend void A<U>::f();
#else
  template<class U> requires C<U> friend void A<U>::f();
#endif
};
