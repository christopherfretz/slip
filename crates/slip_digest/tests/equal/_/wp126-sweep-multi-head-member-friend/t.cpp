// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 5 - 2+ template parameter lists):
// member-of-outer-template friend with 2 template heads inside 2-level nested
// class templates (outer depth 0, inner depth 1, friend heads depth 2 & 3).
namespace N {
template<class T> struct Host {
  template<class U> void f(T, U);
};
template<class A> struct Outer {
  template<class K> struct Inner {
#ifdef B
    template<class T> template<class U> friend void N::Host<T>::f(T, U);
#else
    template<class T> template<class U> friend void Host<T>::f(T, U);
#endif
  };
};
}
N::Outer<int>::Inner<long> inst;
