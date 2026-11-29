// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 6 - both orders differ):
// X1 declared AFTER befriending class S1; X2 declared BEFORE befriending class S2.
// Changing the head requires-clause changes both S1/S2 and their friend units.
template<class T> concept C1 = sizeof(T) == 4;
template<class T> concept C2 = sizeof(T) == 8;
namespace N {
struct S1 {
#ifdef B
  template<class U> requires C2<U> friend class X1;
#else
  template<class U> requires C1<U> friend class X1;
#endif
};
#ifdef B
template<class U> requires C2<U> class X1 { int m; };
template<class U> requires C2<U> class X2;
#else
template<class U> requires C1<U> class X1 { int m; };
template<class U> requires C1<U> class X2;
#endif
struct S2 {
#ifdef B
  template<class U> requires C2<U> friend class N::X2;
#else
  template<class U> requires C1<U> friend class N::X2;
#endif
};
}
