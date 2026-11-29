// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 1 - #include differ): member-function-template
// friend with trailing requires-clause across #include differs when constraint changes.
#include "decl.h"
template<class V> struct S {
#ifdef B
  template<class U> friend void N::A::f(U) requires C2<U>;
#else
  template<class U> friend void N::A::f(U) requires C1<U>;
#endif
};
S<int> s;
