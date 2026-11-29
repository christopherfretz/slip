// std: c++20
#include "side.h"
// WP-126 FR1 (SF2a): dependent special-member constructor vs destructor friend with no matched pattern member (`entity` none, `name` empty) must differ (`FriendForm::kind`).
template<class T> struct A { struct X; };
template<class T> struct S {
#ifdef B
  friend A<T>::X::~X();
#else
  friend A<T>::X::X();
#endif
};
