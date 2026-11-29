// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 2 - macro expansion differ): macro-expanded
// member-function-template friend with TTP and trailing requires-clause differs on constraint.
template<class T> concept C1 = sizeof(T) == 4;
template<class T> concept C2 = sizeof(T) == 8;
#define FRIEND_DEP(CONC) template<class T, template<class> class TT> friend void N::A::f(TT<T>) requires CONC<T>
namespace N {
struct A {
  template<class T, template<class> class TT> void f(TT<T>) requires C1<T>;
  template<class T, template<class> class TT> void f(TT<T>) requires C2<T>;
};
}
template<class V> struct S {
#ifdef B
  FRIEND_DEP(C2);
#else
  FRIEND_DEP(C1);
#endif
};
S<int> s;
