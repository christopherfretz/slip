// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 4 - inline + anonymous namespace differ):
// member-function-template friend inside anonymous + inline namespace differs on requires.
template<class T> concept C1 = sizeof(T) == 4;
template<class T> concept C2 = sizeof(T) == 8;
namespace {
inline namespace V1 {
struct Host {
  template<class U> void f(U) requires C1<U>;
  template<class U> void f(U) requires C2<U>;
};
template<class V> struct S {
#ifdef B
  template<class U> friend void V1::Host::f(U) requires C2<U>;
#else
  template<class U> friend void Host::f(U) requires C1<U>;
#endif
};
}
}
S<int> s;
