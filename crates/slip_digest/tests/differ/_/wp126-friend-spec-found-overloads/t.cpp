// std: c++20
#include "side.h"
// WP-126 FR1 (SF2b): dependent friend specialisation with multiple templates in `found` (`entity` is none) must differ (`FriendForm::found`).
template<class T> int f(T);
template<class T> int f(T, int);
template<class T> int g(T);
template<class T> int g(T, int);
template<class U> struct S {
#ifdef B
  friend int g<U>(U);
#else
  friend int f<U>(U);
#endif
};
