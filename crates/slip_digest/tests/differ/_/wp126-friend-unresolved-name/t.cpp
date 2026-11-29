// std: c++20
#include "side.h"
// WP-126 FR1 (kills R4): unresolved [temp.friend]/5 friend with no primary candidate (`entity` none, `found` empty) differing only in `FriendForm::name`.
template<class T> struct A {};
template<class T> struct S {
#ifdef B
  template<class U> friend void A<U>::g();
#else
  template<class U> friend void A<U>::f();
#endif
};
