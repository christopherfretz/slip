// std: c++20
#include "side.h"
// WP-126 item 1: [temp.friend]/5 member friend naming a different member of the same signature must differ.
namespace n {
template<class T> struct S {
  int f(T&);
  int g(T&);
};
}
template<class V> class X {
  int p = 4;
#ifdef B
  template<class T> friend int n::S<T>::g(T&);
#else
  template<class T> friend int n::S<T>::f(T&);
#endif
};
