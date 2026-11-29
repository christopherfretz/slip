// std: c++20
#include "side.h"
// WP-126 item 1 (kills M7): [temp.friend]/5 member template friends differing only in `FriendForm::requires`.
template<class T> concept C = sizeof(T) == 4;
template<class T> concept D = sizeof(T) == 8;
template<class T> struct A {
  template<class V> void h(V) requires C<V>;
  template<class V> void h(V) requires D<V>;
};
template<class T> struct S {
#ifdef B
  template<class U> template<class V> friend void A<U>::h(V) requires D<V>;
#else
  template<class U> template<class V> friend void A<U>::h(V) requires C<V>;
#endif
};
