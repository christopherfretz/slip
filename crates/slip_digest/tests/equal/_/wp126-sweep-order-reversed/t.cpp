// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 6 - both orders reversed, A: before / B: after):
// primary template declared BEFORE befriending class template S<V> (qualified) vs
// AFTER (unqualified), instantiated on both sides.
// WP-434 follows Kiln's pattern-friend link to the later namespace declaration,
// so both spellings grant friendship to the same template.
template<class T> struct Box {};
namespace N {
#ifndef B
template<class U = int, template<class = long> class TT = Box>
  requires (sizeof(U) > 0)
class X;
#endif
template<class V> struct S {
#ifndef B
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class N::X;
#else
  template<class U, template<class> class TT> requires (sizeof(U) > 0) friend class X;
#endif
};
#ifdef B
template<class U = int, template<class = long> class TT = Box>
  requires (sizeof(U) > 0)
class X;
#endif
}
N::S<int> s;
